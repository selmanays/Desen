//! Development-only shell HTTP transport. Session cookies remain in the
//! operator's private curl jar and are never part of engine bindings or state.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use desen_core::base::json::{self, Json};
use desen_frame::{Header, HttpBody, HttpMethod, HttpRequest, Response, ResponsePart};

const MAX_BODY: usize = 16 * 1024 * 1024;

pub struct Bridge {
    origin: String,
    cookie_jar: PathBuf,
    pub bindings: Vec<u8>,
    pub writes: usize,
    pub publication: Option<Json>,
    pub snapshot: Option<Json>,
}

impl Bridge {
    pub fn new(origin: &str, bindings: Vec<u8>, cookie_jar: &Path) -> Result<Self, String> {
        let (scheme, authority) = origin.split_once("://").ok_or("the transport origin needs a scheme")?;
        if scheme != "https"
            && !matches!(origin, "http://127.0.0.1:8000" | "http://localhost:8000" | "http://[::1]:8000")
        {
            return Err("the transport origin requires HTTPS or the existing loopback port 8000".into());
        }
        if authority.is_empty()
            || authority.len() > 300
            || !authority
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b':' | b'[' | b']'))
        {
            return Err("the transport origin must have one plain authority".into());
        }
        if bindings.len() > MAX_BODY {
            return Err("bindings exceed the input limit".into());
        }
        let value = json::parse_bytes(&bindings).map_err(|error| error.to_string())?;
        if value.get("api") != Some(&Json::String(origin.into()))
            || value.get("cookies") != Some(&Json::Bool(true))
        {
            return Err("the bindings must explicitly use this origin and session cookies".into());
        }
        let metadata = fs::symlink_metadata(cookie_jar).map_err(|error| error.to_string())?;
        if !metadata.is_file() || metadata.len() > 64 * 1024 {
            return Err("the cookie jar must be an ordinary bounded private file".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o077 != 0 {
                return Err("the cookie jar must have mode 0600".into());
            }
        }
        let cookie_jar = cookie_jar.canonicalize().map_err(|error| error.to_string())?;
        if cookie_jar.to_str().is_none_or(|path| path.chars().any(char::is_control)) {
            return Err("the cookie jar needs a plain UTF-8 path".into());
        }
        Ok(Self { origin: origin.into(), cookie_jar, bindings, writes: 0, publication: None, snapshot: None })
    }

    pub fn handle(&mut self, request: &HttpRequest) -> Result<Vec<Response>, String> {
        if !account_url(&self.origin, &request.url)
            || request.stream.is_some()
            || !request.credentials.is_empty()
        {
            return Err("the authoring HTTP request must stay on its configured account origin".into());
        }
        let scratch = Scratch::new()?;
        let method = match request.method {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
            HttpMethod::Put => "PUT",
            HttpMethod::Patch => "PATCH",
            HttpMethod::Delete => "DELETE",
        };
        let mut config = format!(
            "url = {}\nrequest = {}\ndump-header = {}\noutput = {}\nheader = {}\n",
            quote(&request.url),
            quote(method),
            quote(&scratch.0.join("headers").display().to_string()),
            quote(&scratch.0.join("response").display().to_string()),
            quote(&format!("Origin: {}", self.origin)),
        );
        if request.cookies {
            config.push_str(&format!(
                "cookie = {}\ncookie-jar = {}\n",
                quote(&self.cookie_jar.display().to_string()),
                quote(&self.cookie_jar.display().to_string())
            ));
        }
        if let Some(body) = &request.body {
            let HttpBody::Bytes(bytes) = body else {
                return Err("authoring transport requires the ordinary contract byte body".into());
            };
            if bytes.len() > MAX_BODY {
                return Err("authoring request exceeds its byte limit".into());
            }
            private_write(&scratch.0.join("body"), bytes)?;
            config.push_str(&format!(
                "data-binary = {}\n",
                quote(&format!("@{}", scratch.0.join("body").display()))
            ));
        }
        for header in &request.headers {
            if header.name.is_empty()
                || !header.name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                || header.value.contains(['\r', '\n', '\0'])
                || ["cookie", "authorization", "origin", "host"]
                    .iter()
                    .any(|name| header.name.eq_ignore_ascii_case(name))
            {
                return Err("authoring request contains an invalid or shell-owned header".into());
            }
            config.push_str(&format!("header = {}\n", quote(&format!("{}: {}", header.name, header.value))));
        }
        let timeout = (f64::from(request.timeout) / 1000.0).clamp(0.001, 60.0).to_string();
        let mut child = Command::new("/usr/bin/curl")
            .args([
                "--disable",
                "--silent",
                "--show-error",
                "--noproxy",
                "*",
                "--path-as-is",
                "--max-time",
                &timeout,
                "--max-filesize",
                "16777216",
                "--config",
                "-",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| error.to_string())?;
        child
            .stdin
            .take()
            .ok_or("curl has no configuration input")?
            .write_all(config.as_bytes())
            .map_err(|error| error.to_string())?;
        if !child.wait().map_err(|error| error.to_string())?.success() {
            return Err("the configured account HTTP transport failed".into());
        }
        let head = String::from_utf8(read_limited(&scratch.0.join("headers"), 64 * 1024)?)
            .map_err(|error| error.to_string())?;
        let body = read_limited(&scratch.0.join("response"), MAX_BODY)?;
        let head = head
            .rsplit("\r\n\r\n")
            .find(|part| part.starts_with("HTTP/"))
            .ok_or("HTTP response has no head")?;
        let mut lines = head.split("\r\n");
        let status = lines
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .ok_or("HTTP response has no status")?
            .parse::<u16>()
            .map_err(|error| error.to_string())?;
        let headers = lines
            .filter_map(|line| {
                let (name, value) = line.split_once(':')?;
                // Cookies belong to the shell jar, never the engine's response.
                (!name.eq_ignore_ascii_case("set-cookie"))
                    .then(|| Header { name: name.into(), value: value.trim().into() })
            })
            .collect();
        if (200..300).contains(&status) {
            if request.method == HttpMethod::Put {
                self.writes += 1;
            }
            if let Ok(value) = json::parse_bytes(&body) {
                if request.url.ends_with("/publish") {
                    self.publication = Some(value.clone());
                }
                if value.get("files").is_some() && value.get("revision").is_some() {
                    self.snapshot = Some(value);
                }
            }
        }
        Ok(vec![
            Response { request: request.id, part: ResponsePart::Head { status, headers } },
            Response { request: request.id, part: ResponsePart::Chunk { bytes: body } },
            Response { request: request.id, part: ResponsePart::End },
        ])
    }
}

fn account_url(origin: &str, url: &str) -> bool {
    if url.len() > 8192 || url.contains('#') || url.chars().any(char::is_control) {
        return false;
    }
    let Some(path) = url.strip_prefix(origin).map(|rest| rest.split('?').next().unwrap_or(rest)) else {
        return false;
    };
    if !path.starts_with("/app/v1/") {
        return false;
    }
    let mut decoded = Vec::with_capacity(path.len());
    let mut bytes = path.bytes();
    while let Some(byte) = bytes.next() {
        let byte = if byte == b'%' {
            let Some(high) = bytes.next().and_then(|byte| (byte as char).to_digit(16)) else {
                return false;
            };
            let Some(low) = bytes.next().and_then(|byte| (byte as char).to_digit(16)) else {
                return false;
            };
            (high * 16 + low) as u8
        } else {
            byte
        };
        if byte == b'%' || byte == b'\\' || byte.is_ascii_control() {
            return false;
        }
        decoded.push(byte);
    }
    !decoded.split(|byte| *byte == b'/').any(|part| matches!(part, b"." | b".."))
}

#[test]
fn account_transport_rejects_paths_that_escape_its_origin_namespace() {
    let origin = "https://example.test";
    assert!(account_url(origin, "https://example.test/app/v1/projects/opaque-id?revision=x"));
    for path in [
        "/app/v1/../../outside",
        "/app/v1/%2e%2e/outside",
        "/app/v1/x%2f..%2f../outside",
        "/app/v1/%252e%252e/outside",
        "/app/v1/..%5coutside",
        "/app/v1/x#outside",
    ] {
        assert!(!account_url(origin, &format!("{origin}{path}")), "{path}");
    }
    assert!(!account_url(origin, "https://example.test.attacker.invalid/app/v1/projects"));
}

fn quote(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}
fn read_limited(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|error| error.to_string())?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() > limit {
        return Err("transport file exceeds its byte limit".into());
    }
    Ok(bytes)
}
fn private_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).map_err(|error| error.to_string())?.write_all(bytes).map_err(|error| error.to_string())
}
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            "desen-ui-http-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&path).map_err(|error| error.to_string())?;
        Ok(Self(path))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
