//! A bounded local HTTP endpoint for publication, distribution and a supplied
//! static web directory. It never embeds a product design or a credential.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;

use desen_core::base::{
    archive::{Archive, Entry},
    base64,
    json::{self, Json},
};
use desen_store::Files;

use super::{Error, MAX_PUBLICATION_BYTES, Publication, Registry};

const MAX_HEADERS: usize = 64 * 1024;
const MAX_BODY: usize = 24 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Options {
    pub root: PathBuf,
    pub web: Option<PathBuf>,
    pub cli_releases: Option<PathBuf>,
    pub package: Option<PathBuf>,
    pub token_file: PathBuf,
    pub port: u16,
    pub public_url: Option<String>,
    /// The origin of the pages a reverse proxy serves together with the
    /// registry: browser requests may carry it as their `Origin`.
    pub origin: Option<String>,
}

impl Options {
    pub fn parse(args: &[String]) -> Result<Self, String> {
        let mut values = BTreeMap::new();
        let mut at = 0;
        while let Some(flag) = args.get(at) {
            if !matches!(
                flag.as_str(),
                "--root"
                    | "--web"
                    | "--cli-releases"
                    | "--package"
                    | "--token-file"
                    | "--port"
                    | "--public-url"
                    | "--origin"
            ) {
                return Err(format!("unknown option {flag}"));
            }
            let value = args.get(at + 1).ok_or_else(|| format!("{flag} needs a value"))?;
            if values.insert(flag.as_str(), value.as_str()).is_some() {
                return Err(format!("{flag} was repeated"));
            }
            at += 2;
        }
        Ok(Self {
            root: values.get("--root").map_or_else(|| PathBuf::from("registry"), PathBuf::from),
            web: values.get("--web").map(PathBuf::from),
            cli_releases: values.get("--cli-releases").map(PathBuf::from),
            package: values.get("--package").map(PathBuf::from),
            token_file: values
                .get("--token-file")
                .map(PathBuf::from)
                .ok_or_else(|| "--token-file is required".to_owned())?,
            port: values.get("--port").map_or(Ok(8000), |port| {
                port.parse::<u16>().map_err(|_| "--port must be an integer from 0 to 65535".to_owned())
            })?,
            public_url: values.get("--public-url").map(|value| public_url(value)).transpose()?,
            origin: values.get("--origin").map(|value| origin(value)).transpose()?,
        })
    }
}

/// An origin exactly as a browser sends it: `https://` and a lowercase
/// host, or `http://` and a loopback host, with a port only when it is not
/// the scheme's default, and nothing after it.
fn origin(value: &str) -> Result<String, String> {
    let invalid = || {
        "--origin must be an HTTPS origin, or an HTTP one on localhost, 127.0.0.1 or [::1], written as browsers send it: lowercase, without a path, query, fragment, user info or default port"
            .to_owned()
    };
    let (scheme, authority) = value.split_once("://").ok_or_else(invalid)?;
    let (host, port) = match authority.strip_prefix('[') {
        Some(rest) => {
            let (address, port) = rest.split_once(']').ok_or_else(invalid)?;
            (&authority[..address.len() + 2], port)
        }
        None => {
            authority.split_once(':').map_or((authority, ""), |(host, _)| (host, &authority[host.len()..]))
        }
    };
    let default = match scheme {
        "https" => 443,
        "http" if matches!(host, "localhost" | "127.0.0.1" | "[::1]") => 80,
        _ => return Err(invalid()),
    };
    let domain = host.strip_suffix('.').unwrap_or(host);
    if host != "[::1]"
        && (domain.len() > 253
            || domain.split('.').any(|label| {
                label.is_empty()
                    || label.len() > 63
                    || label.starts_with('-')
                    || label.ends_with('-')
                    || !label
                        .bytes()
                        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
            }))
    {
        return Err(invalid());
    }
    if let Some(digits) = port.strip_prefix(':') {
        let number = digits.parse::<u16>().map_err(|_| invalid())?;
        if digits.starts_with('0') || !digits.bytes().all(|byte| byte.is_ascii_digit()) || number == default {
            return Err(invalid());
        }
    } else if !port.is_empty() {
        return Err(invalid());
    }
    Ok(value.into())
}

fn public_url(value: &str) -> Result<String, String> {
    let invalid = || {
        "public URL must be an HTTPS base URL without credentials, query, fragment or shell characters"
            .to_owned()
    };
    if !value.get(..8).is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
        || !value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'/' | b'.' | b'-' | b'_' | b'~' | b'%')
        })
    {
        return Err(invalid());
    }
    let after = value.get(8..).ok_or_else(invalid)?;
    let (authority, path) = after.split_once('/').unwrap_or((after, ""));
    let host = if let Some((host, port)) = authority.split_once(':') {
        if port.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit()) || port.parse::<u16>().is_err()
        {
            return Err(invalid());
        }
        host
    } else {
        authority
    };
    let domain = host.strip_suffix('.').unwrap_or(host);
    if domain.len() > 253
        || domain.split('.').any(|label| {
            label.is_empty()
                || label.len() > 63
                || !label.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
                || !label.as_bytes().last().is_some_and(u8::is_ascii_alphanumeric)
                || !label.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
    {
        return Err(invalid());
    }
    let mut bytes = path.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'%'
            && !(bytes.next().is_some_and(|byte| byte.is_ascii_hexdigit())
                && bytes.next().is_some_and(|byte| byte.is_ascii_hexdigit()))
        {
            return Err(invalid());
        }
    }
    Ok(format!("https://{}/", after.trim_end_matches('/')))
}

pub struct Server {
    listener: TcpListener,
    state: Arc<State>,
}

struct State {
    registry: Registry,
    web: Option<PathBuf>,
    cli_releases: Option<PathBuf>,
    package: Option<PathBuf>,
    token: String,
    address: SocketAddr,
    registry_url: String,
    origin: Option<String>,
}

impl Server {
    pub fn bind(options: &Options) -> Result<Self, Error> {
        let configured_url =
            options.public_url.as_deref().map(public_url).transpose().map_err(Error::Invalid)?;
        let configured_origin = options.origin.as_deref().map(origin).transpose().map_err(Error::Invalid)?;
        let token = fs::read_to_string(&options.token_file)?;
        let token = token.trim().to_owned();
        if token.len() < 32 || token.len() > 4096 || token.bytes().any(|byte| byte <= 0x20 || byte >= 0x7f) {
            return Err(Error::Invalid(
                "the local registry token must be 32 to 4096 visible ASCII bytes".into(),
            ));
        }
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, options.port))?;
        let address = listener.local_addr()?;
        let state = Arc::new(State {
            registry: Registry::open(&options.root)?,
            web: options.web.as_ref().map(fs::canonicalize).transpose()?,
            cli_releases: options.cli_releases.as_ref().map(fs::canonicalize).transpose()?,
            package: options.package.as_ref().map(fs::canonicalize).transpose()?,
            token,
            address,
            registry_url: configured_url.unwrap_or_else(|| format!("http://{address}/")),
            origin: configured_origin,
        });
        Ok(Self { listener, state })
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// Handles one connection, used by integration tests and embedders.
    pub fn serve_one(&self) -> io::Result<()> {
        let (stream, _) = self.listener.accept()?;
        self.state.handle(stream)
    }

    pub fn run(self) -> io::Result<()> {
        let active = Arc::new(AtomicUsize::new(0));
        for stream in self.listener.incoming() {
            let stream = stream?;
            if active
                .fetch_update(Ordering::AcqRel, Ordering::Acquire, |count| (count < 16).then_some(count + 1))
                .is_err()
            {
                let mut stream = stream;
                let _ = response(&mut stream, 503, "application/json", error_json("registry is busy"), false);
                continue;
            }
            let state = self.state.clone();
            let active = active.clone();
            std::thread::spawn(move || {
                let _ = state.handle(stream);
                active.fetch_sub(1, Ordering::Release);
            });
        }
        Ok(())
    }
}

struct Request {
    method: String,
    target: String,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

fn read_request(stream: &TcpStream) -> Result<Request, (u16, String)> {
    let mut reader = BufReader::new(stream);
    let mut head = Vec::new();
    loop {
        let start = head.len();
        reader
            .by_ref()
            .take((MAX_HEADERS + 1 - head.len()) as u64)
            .read_until(b'\n', &mut head)
            .map_err(|error| (400, error.to_string()))?;
        if head.len() > MAX_HEADERS {
            return Err((431, "request headers are too large".into()));
        }
        if head.len() == start {
            return Err((400, "request headers ended early".into()));
        }
        if head[start..] == *b"\r\n" {
            break;
        }
    }
    let head = std::str::from_utf8(&head).map_err(|_| (400, "request headers are not UTF-8".into()))?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (first.next(), first.next(), first.next(), first.next())
    else {
        return Err((400, "invalid request line".into()));
    };
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Err((505, "unsupported HTTP version".into()));
    }
    let mut headers = BTreeMap::new();
    for line in lines.filter(|line| !line.is_empty()) {
        let (name, value) = line.split_once(':').ok_or_else(|| (400, "invalid request header".into()))?;
        let name = name.to_ascii_lowercase();
        if name.is_empty()
            || !name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            || headers.insert(name, value.trim().to_owned()).is_some()
        {
            return Err((400, "invalid or repeated request header".into()));
        }
    }
    if headers.contains_key("transfer-encoding") {
        return Err((400, "chunked request bodies are unsupported".into()));
    }
    let length = headers.get("content-length").map_or(Ok(0), |length| {
        length.parse::<usize>().map_err(|_| (400, "invalid content length".into()))
    })?;
    if length > MAX_BODY {
        return Err((413, "publication request is too large".into()));
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).map_err(|_| (400, "request body ended early".into()))?;
    Ok(Request { method: method.into(), target: target.into(), headers, body })
}

impl State {
    fn handle(&self, mut stream: TcpStream) -> io::Result<()> {
        stream.set_read_timeout(Some(Duration::from_secs(15)))?;
        stream.set_write_timeout(Some(Duration::from_secs(15)))?;
        if !stream.peer_addr()?.ip().is_loopback() {
            return response(
                &mut stream,
                403,
                "application/json",
                error_json("loopback access required"),
                false,
            );
        }
        let request = match read_request(&stream) {
            Ok(request) => request,
            Err((status, message)) => {
                return response(&mut stream, status, "application/json", error_json(&message), false);
            }
        };
        let host = format!("127.0.0.1:{}", self.address.port());
        let local = format!("localhost:{}", self.address.port());
        if request.headers.get("host").is_some_and(|value| value != &host && value != &local)
            || request.headers.get("origin").is_some_and(|value| {
                value != &format!("http://{host}")
                    && value != &format!("http://{local}")
                    && self.origin.as_ref() != Some(value)
            })
        {
            return response(
                &mut stream,
                403,
                "application/json",
                error_json("foreign host or origin refused"),
                false,
            );
        }
        let result =
            if request.target.starts_with("/v1/") { self.api(&request) } else { self.static_file(&request) };
        match result {
            Ok((status, content_type, body)) => {
                response(&mut stream, status, content_type, body, request.method == "HEAD")
            }
            Err((status, message)) => response(
                &mut stream,
                status,
                "application/json",
                error_json(&message),
                request.method == "HEAD",
            ),
        }
    }

    fn api(&self, request: &Request) -> Result<(u16, &'static str, Vec<u8>), (u16, String)> {
        if request.target == "/v1/builds" {
            if request.method != "POST" {
                return Err((405, "registration uses POST".into()));
            }
            self.authorize(request)?;
            let body = json::parse_bytes(&request.body).map_err(|error| (400, error.to_string()))?;
            let (identity, engine, bindings) = build_fields(&body, "bindings")?;
            let registration =
                self.registry.register(identity, engine, bindings.as_bytes()).map_err(http_error)?;
            return Ok((201, "application/json", registration.metadata().to_text().into_bytes()));
        }
        if request.target == "/v1/releases" {
            if request.method != "POST" {
                return Err((405, "release lookup uses POST".into()));
            }
            let body = json::parse_bytes(&request.body).map_err(|error| (400, error.to_string()))?;
            // An installed app asks for the metadata only (`"archive":
            // false`, 09 §7.4) and fetches an archive it does not have yet
            // from its immutable address; `desen pull` takes it inline. An
            // installed app names its `platform`: a publication that does
            // not reach it is no release for it.
            let Json::Object(mut members) = body else {
                return Err((400, "app build needs exactly identity, engine and bindings metadata".into()));
            };
            let mut take =
                |key: &str| members.iter().position(|(name, _)| name == key).map(|at| members.remove(at).1);
            let inline = match take("archive") {
                None => true,
                Some(Json::Bool(false)) => false,
                Some(_) => return Err((400, "archive is false when given".into())),
            };
            let platform = match take("platform") {
                None => None,
                Some(Json::String(platform)) => Some(platform),
                Some(_) => return Err((400, "platform is text when given".into())),
            };
            let body = Json::Object(members);
            let (identity, engine, bindings_hash) = build_fields(&body, "bindingsHash")?;
            let publication = self
                .registry
                .released(identity, engine, bindings_hash, platform.as_deref())
                .map_err(http_error)?;
            let answer = if inline { distribution(&publication) } else { publication.metadata() };
            return Ok((200, "application/json", answer.to_text().into_bytes()));
        }
        if request.target == "/v1/publications" {
            if request.method != "POST" {
                return Err((405, "publication uses POST".into()));
            }
            let expected = format!("Bearer {}", self.token);
            if !request
                .headers
                .get("authorization")
                .is_some_and(|value| constant_equal(value.as_bytes(), expected.as_bytes()))
            {
                return Err((401, "publication authorization required".into()));
            }
            if request
                .headers
                .get("content-type")
                .is_none_or(|value| value.split(';').next() != Some("application/json"))
            {
                return Err((415, "publication content type must be application/json".into()));
            }
            let (files, targets) =
                decode_publication(&request.body).map_err(|error| (400, error.to_string()))?;
            let mut receipt = Vec::new();
            self.registry
                .publish_for(&files, targets.as_deref(), |publication| {
                    receipt = publication_receipt(publication, &self.registry_url)?;
                    if receipt.len() > MAX_PUBLICATION_BYTES {
                        return Err(Error::Invalid(
                            "publication receipt exceeds the 16 MiB HTTP response budget".into(),
                        ));
                    }
                    Ok(())
                })
                .map_err(http_error)?;
            return Ok((201, "application/json", receipt));
        }
        if let Some(target) = request.target.strip_prefix("/v1/packages/") {
            if request.method != "GET" && request.method != "HEAD" {
                return Err((405, "distribution uses GET".into()));
            }
            // `owner/name/archive`: one version's archive bytes, which never
            // change; an app checks them against the hash its release lookup
            // gave (09 §12.8). An identity is two path components, so a
            // package named `archive` stays `owner/archive`.
            let (path, query) = target.split_once('?').map_or((target, None), |(p, q)| (p, Some(q)));
            if let [owner, name, "archive"] = path.split('/').collect::<Vec<_>>()[..] {
                let version = query
                    .and_then(|q| q.strip_prefix("version="))
                    .ok_or_else(|| (400, "an archive needs its version query".into()))?;
                let publication =
                    self.registry.get(&format!("{owner}/{name}"), Some(version)).map_err(http_error)?;
                return Ok((200, "application/octet-stream", publication.archive.clone()));
            }
            let (identity, version) = if let Some((identity, query)) = target.split_once('?') {
                let version = query
                    .strip_prefix("version=")
                    .ok_or_else(|| (400, "only a version query is accepted".into()))?;
                (identity, Some(version))
            } else {
                (target, None)
            };
            let publication = self.registry.get(identity, version).map_err(http_error)?;
            return Ok((200, "application/json", distribution(&publication).to_text().into_bytes()));
        }
        Err((404, "unknown registry endpoint".into()))
    }

    fn authorize(&self, request: &Request) -> Result<(), (u16, String)> {
        let expected = format!("Bearer {}", self.token);
        if !request
            .headers
            .get("authorization")
            .is_some_and(|value| constant_equal(value.as_bytes(), expected.as_bytes()))
        {
            return Err((401, "registration authorization required".into()));
        }
        if request
            .headers
            .get("content-type")
            .is_none_or(|value| value.split(';').next() != Some("application/json"))
        {
            return Err((415, "registration content type must be application/json".into()));
        }
        Ok(())
    }

    fn static_file(&self, request: &Request) -> Result<(u16, &'static str, Vec<u8>), (u16, String)> {
        if request.method != "GET" && request.method != "HEAD" {
            return Err((405, "static files use GET".into()));
        }
        let path = request.target.split('?').next().unwrap_or_default();
        if path == "/install.sh" || path.starts_with("/releases/") {
            return self.cli_release(path);
        }
        if path == "/app.dsnpkg"
            && let Some(package) = &self.package
        {
            return archive_directory(package)
                .map(|archive| (200, "application/octet-stream", archive.to_bytes()))
                .map_err(|error| (500, error.to_string()));
        }
        let root = self.web.as_ref().ok_or_else(|| (404, "no web directory configured".into()))?;
        let mut file = root.clone();
        if !path.starts_with('/') {
            return Err((400, "relative request target refused".into()));
        }
        for part in path.split('/').filter(|part| !part.is_empty()) {
            if part.starts_with('.') || part.contains(['\\', ':', '%', '\0']) {
                return Err((404, "invalid static path".into()));
            }
            file.push(part);
        }
        if file.is_dir() {
            file.push("index.html");
        }
        let canonical = fs::canonicalize(&file).map_err(|_| (404, "static file was not found".into()))?;
        if !canonical.starts_with(root) {
            return Err((404, "static path leaves the web directory".into()));
        }
        let metadata = fs::metadata(&canonical).map_err(|error| (500, error.to_string()))?;
        if !metadata.is_file() || metadata.len() > 64 * 1024 * 1024 {
            return Err((404, "static file unavailable".into()));
        }
        fs::read(canonical)
            .map(|bytes| (200, content_type(&file), bytes))
            .map_err(|error| (500, error.to_string()))
    }

    fn cli_release(&self, path: &str) -> Result<(u16, &'static str, Vec<u8>), (u16, String)> {
        let root = self.cli_releases.as_ref().ok_or_else(|| (404, "no CLI releases configured".into()))?;
        let parts = path.strip_prefix('/').unwrap_or_default().split('/').collect::<Vec<_>>();
        let allowed = parts == ["install.sh"]
            || matches!(parts.as_slice(), ["releases", version, file]
            if valid_release(version) && (*file == "manifest.json" || *file == "SHA256SUMS"
                || (file.starts_with(&format!("desen-{version}-")) && file.ends_with(".tar.gz")
                    && file.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_')))));
        if !allowed {
            return Err((404, "invalid CLI release path".into()));
        }
        let mut file = root.clone();
        for part in parts {
            file.push(part);
            let entry = fs::symlink_metadata(&file).map_err(|_| (404, "CLI release was not found".into()))?;
            if entry.file_type().is_symlink() {
                return Err((404, "CLI release symbolic links are refused".into()));
            }
        }
        let canonical = fs::canonicalize(&file).map_err(|_| (404, "CLI release was not found".into()))?;
        let metadata = fs::metadata(&canonical).map_err(|_| (404, "CLI release was not found".into()))?;
        if !canonical.starts_with(root) || !metadata.is_file() || metadata.len() > 64 * 1024 * 1024 {
            return Err((404, "CLI release is unavailable".into()));
        }
        let mut options = fs::OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            #[cfg(target_os = "macos")]
            options.custom_flags(0x100 | 0x4);
            #[cfg(target_os = "linux")]
            options.custom_flags(0x20000 | 0x800);
        }
        let bytes = options
            .open(&canonical)
            .and_then(|file| {
                if !file.metadata()?.is_file() {
                    return Err(io::Error::other("CLI release must be a regular file"));
                }
                let mut bytes = Vec::new();
                file.take(64 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
                Ok(bytes)
            })
            .map_err(|error| (500, error.to_string()))?;
        if bytes.len() > 64 * 1024 * 1024 {
            return Err((404, "CLI release exceeds the file limit".into()));
        }
        let kind = if path.ends_with(".json") {
            "application/json"
        } else if path.ends_with(".tar.gz") {
            "application/gzip"
        } else {
            "text/plain; charset=utf-8"
        };
        Ok((200, kind, bytes))
    }
}

fn valid_release(version: &str) -> bool {
    if version.len() > 64 {
        return false;
    }
    let (core, suffix) =
        version.split_once('-').map_or((version, None), |(core, suffix)| (core, Some(suffix)));
    let parts = core.split('.').collect::<Vec<_>>();
    parts.len() == 3
        && parts.iter().all(|part| {
            !part.is_empty()
                && (part.len() == 1 || !part.starts_with('0'))
                && part.bytes().all(|byte| byte.is_ascii_digit())
        })
        && suffix.is_none_or(|suffix| {
            suffix.split('.').all(|part| {
                !part.is_empty()
                    && part.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                    && (!part.bytes().all(|byte| byte.is_ascii_digit())
                        || part.len() == 1
                        || !part.starts_with('0'))
            })
        })
}

fn build_fields<'a>(body: &'a Json, third: &str) -> Result<(&'a str, &'a str, &'a str), (u16, String)> {
    if !matches!(body, Json::Object(members) if members.len() == 3) || !super::release::unique_members(body) {
        return Err((400, "app build needs exactly identity, engine and bindings metadata".into()));
    }
    let get = |key: &str| match body.get(key) {
        Some(Json::String(value)) => Ok(value.as_str()),
        _ => Err((400, format!("app build needs text {key}"))),
    };
    Ok((get("identity")?, get("engine")?, get(third)?))
}

fn publication_receipt(publication: &Publication, registry_url: &str) -> Result<Vec<u8>, Error> {
    let Json::Object(mut receipt) = publication.metadata() else {
        return Err(Error::Corrupt("publication metadata is not a record".into()));
    };
    let archive = Archive::read(&publication.archive).map_err(|error| Error::Corrupt(error.to_string()))?;
    receipt.push(("registry".into(), Json::String(registry_url.into())));
    receipt.push((
        "files".into(),
        Json::Object(
            archive
                .entries()
                .iter()
                .map(|entry| {
                    (
                        entry.path.clone(),
                        Json::Object(vec![
                            (
                                "name".into(),
                                Json::String(entry.path.rsplit('/').next().unwrap_or(&entry.path).into()),
                            ),
                            ("type".into(), Json::String("application/octet-stream".into())),
                            ("data".into(), Json::String(base64::encode(&entry.bytes))),
                        ]),
                    )
                })
                .collect(),
        ),
    ));
    Ok(Json::Object(receipt).to_text().into_bytes())
}

fn http_error(error: Error) -> (u16, String) {
    let status = match &error {
        Error::Invalid(_) => 422,
        Error::Missing(_) => 404,
        Error::Storage(desen_store::Error::Conflict { .. }) => 409,
        _ => 500,
    };
    (status, error.to_string())
}

fn constant_equal(a: &[u8], b: &[u8]) -> bool {
    let mut different = a.len() ^ b.len();
    for (left, right) in a.iter().zip(b) {
        different |= usize::from(left ^ right);
    }
    different == 0
}

fn error_json(message: &str) -> Vec<u8> {
    Json::Object(vec![("error".into(), Json::String(message.into()))]).to_text().into_bytes()
}

fn response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: Vec<u8>,
    head_only: bool,
) -> io::Result<()> {
    let reason = match status {
        200 => "OK",
        201 => "Created",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        422 => "Unprocessable Content",
        431 => "Request Header Fields Too Large",
        503 => "Service Unavailable",
        505 => "HTTP Version Not Supported",
        _ => "Internal Server Error",
    };
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    if !head_only {
        stream.write_all(&body)?;
    }
    stream.flush()
}

/// A publication request: its files, and the platforms its release
/// reaches when it names them (`targets`).
pub fn decode_publication(bytes: &[u8]) -> Result<(Files, Option<Vec<String>>), Error> {
    let root = json::parse_bytes(bytes).map_err(|error| Error::Invalid(error.to_string()))?;
    let Json::Object(mut members) = root else {
        return Err(Error::Invalid("publication body needs one files member".into()));
    };
    let targets = match members.iter().position(|(name, _)| name == "targets") {
        Some(at) => Some(crate::platforms(&members.remove(at).1)?),
        None => None,
    };
    Ok((files_of(&Json::Object(members))?, targets))
}

pub fn decode_files(bytes: &[u8]) -> Result<Files, Error> {
    files_of(&json::parse_bytes(bytes).map_err(|error| Error::Invalid(error.to_string()))?)
}

fn files_of(root: &Json) -> Result<Files, Error> {
    if !matches!(root, Json::Object(members) if members.len() == 1 && members[0].0 == "files") {
        return Err(Error::Invalid("publication body needs one files member".into()));
    }
    let Some(Json::Object(entries)) = root.get("files") else {
        return Err(Error::Invalid("publication files must be a map of files".into()));
    };
    let mut result = Files::new();
    let mut total = 0usize;
    for (path, file) in entries {
        if !matches!(file, Json::Object(members) if members.len() == 3 && ["name", "type", "data"].iter().all(|key| members.iter().filter(|(name, _)| name == key).count() == 1))
        {
            return Err(Error::Invalid(format!("file {path} needs exactly name, type and data")));
        }
        let get = |key: &str| match file.get(key) {
            Some(Json::String(text)) => Ok(text.as_str()),
            _ => Err(Error::Invalid(format!("file {path} needs a text {key}"))),
        };
        get("name")?;
        get("type")?;
        let bytes = base64::decode(get("data")?)
            .ok_or_else(|| Error::Invalid(format!("file {path} has invalid base64 data")))?;
        total = total.saturating_add(path.len()).saturating_add(bytes.len());
        if total > MAX_PUBLICATION_BYTES {
            return Err(Error::Invalid("publication source exceeds the 16 MiB request budget".into()));
        }
        if result.insert(path.clone(), bytes).is_some() {
            return Err(Error::Invalid(format!("publication path {path} repeats")));
        }
    }
    Ok(result)
}

pub fn distribution(publication: &Publication) -> Json {
    let Json::Object(mut metadata) = publication.metadata() else {
        return Json::Null;
    };
    metadata.push((
        "archive".into(),
        Json::Object(vec![
            (
                "name".into(),
                Json::String(format!(
                    "{}.dsnpkg",
                    publication.identity.rsplit('/').next().unwrap_or("package")
                )),
            ),
            ("type".into(), Json::String("application/octet-stream".into())),
            ("data".into(), Json::String(base64::encode(&publication.archive))),
        ]),
    ));
    Json::Object(metadata)
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|value| value.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("svg") => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn archive_directory(root: &Path) -> Result<Archive, Error> {
    let mut pending = vec![root.to_owned()];
    let mut entries = Vec::new();
    let mut total = 0usize;
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path)?;
            if metadata.is_dir() {
                pending.push(path);
            } else if metadata.is_file() {
                let relative = path
                    .strip_prefix(root)
                    .map_err(|_| Error::Invalid("archive path leaves its root".into()))?
                    .to_str()
                    .ok_or_else(|| Error::Invalid("archive path is not UTF-8".into()))?
                    .replace('\\', "/");
                if metadata.len() > MAX_PUBLICATION_BYTES as u64
                    || total.saturating_add(metadata.len() as usize).saturating_add(relative.len())
                        > MAX_PUBLICATION_BYTES
                {
                    return Err(Error::Invalid(
                        "package archive exceeds the 16 MiB development-server budget".into(),
                    ));
                }
                let bytes = fs::read(&path)?;
                total = total.saturating_add(bytes.len()).saturating_add(relative.len());
                if total > MAX_PUBLICATION_BYTES {
                    return Err(Error::Invalid(
                        "package archive exceeds the 16 MiB development-server budget".into(),
                    ));
                }
                entries.push(Entry { path: relative, bytes });
            } else {
                return Err(Error::Invalid("package archive contains a non-regular entry".into()));
            }
        }
    }
    Archive::from_entries(entries).map_err(|error| Error::Invalid(error.to_string()))
}
