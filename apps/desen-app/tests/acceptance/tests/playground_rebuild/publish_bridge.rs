//! Development shell transport for publishing through the existing local server.
//! The operator credential stays in the shell and is never written to bindings.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use desen_core::base::{
    archive::Archive,
    json::{self, Json},
};
use desen_frame::{Header, HttpBody, HttpMethod, HttpRequest, Response, ResponsePart};

const ENDPOINT: &str = "http://127.0.0.1:8000/v1/publications";
const SLOT: &str = "registry-operator";
const MAX_RESPONSE: usize = 16 * 1024 * 1024;

pub struct Bridge {
    token: String,
    pub bindings: Vec<u8>,
    pub receipt: Option<Json>,
}

impl Bridge {
    #[allow(dead_code)]
    pub fn new(archive: &[u8], token: &Path) -> Result<Self, String> {
        if fs::symlink_metadata(token).map_err(|error| error.to_string())?.file_type().is_symlink() {
            return Err("the operator credential must be an ordinary private file".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if fs::metadata(token).map_err(|error| error.to_string())?.permissions().mode() & 0o077 != 0 {
                return Err("the operator credential file must have mode 0600".into());
            }
        }
        let token = String::from_utf8(read_limited(token, 4096)?).map_err(|error| error.to_string())?;
        let token = token.trim().to_owned();
        if !(32..=4096).contains(&token.len()) || !token.bytes().all(|byte| (0x21..=0x7e).contains(&byte)) {
            return Err("the operator credential must contain 32 to 4096 visible ASCII bytes".into());
        }
        let files = Archive::read(archive)
            .map_err(|error| error.to_string())?
            .into_entries()
            .into_iter()
            .map(|entry| (entry.path, entry.bytes))
            .collect::<Vec<_>>();
        let (package, diagnostics) = desen_core::syntax::parse_package(&files);
        if diagnostics.iter().any(|diagnostic| diagnostic.is_error()) {
            return Err("the captured editor package has parse errors".into());
        }
        let package = package.ok_or("the captured editor has no package")?;
        let identity = format!("{}/{}", package.manifest.owner, package.manifest.name);
        let bindings = Json::Object(vec![
            ("desen".into(), Json::Number(1.)),
            ("package".into(), Json::String(identity)),
            ("api".into(), Json::String("http://127.0.0.1:8000".into())),
            (
                "credentials".into(),
                Json::Object(vec![(
                    SLOT.into(),
                    Json::Object(vec![
                        ("header".into(), Json::String("Authorization".into())),
                        ("format".into(), Json::String("Bearer {value}".into())),
                        ("persist".into(), Json::Bool(false)),
                    ]),
                )]),
            ),
            (
                "actions".into(),
                Json::Object(vec![(
                    "publish".into(),
                    Json::Object(vec![
                        ("post".into(), Json::String("/v1/publications".into())),
                        (
                            "errors".into(),
                            Json::Object(vec![
                                ("invalid-design".into(), Json::Array(vec![Json::Number(422.)])),
                                ("unauthorized".into(), Json::Array(vec![Json::Number(401.)])),
                            ]),
                        ),
                    ]),
                )]),
            ),
        ])
        .to_text()
        .into_bytes();
        Ok(Self { token, bindings, receipt: None })
    }

    pub fn handle(&mut self, request: &HttpRequest) -> Result<Vec<Response>, String> {
        if request.url != ENDPOINT
            || request.method != HttpMethod::Post
            || request.cookies
            || request.stream.is_some()
        {
            return Err("bootstrap publishing only accepts POST to the existing loopback registry".into());
        }
        if request.credentials.len() != 1
            || request.credentials[0].slot != SLOT
            || request.credentials[0].header != "Authorization"
            || request.credentials[0].format != "Bearer {value}"
        {
            return Err("publication did not request the shell's operator credential slot".into());
        }
        let Some(HttpBody::Bytes(body)) = &request.body else {
            return Err("publication must emit its ordinary JSON byte body".into());
        };
        if body.len() > 24 * 1024 * 1024 {
            return Err("publication request exceeds the HTTP body limit".into());
        }
        let scratch = Scratch::new()?;
        private_write(&scratch.0.join("body"), body)?;
        let mut config = format!(
            "url = {}\nrequest = \"POST\"\ndata-binary = {}\ndump-header = {}\noutput = {}\nheader = {}\n",
            quote(ENDPOINT),
            quote(&format!("@{}", scratch.0.join("body").display())),
            quote(&scratch.0.join("headers").display().to_string()),
            quote(&scratch.0.join("response").display().to_string()),
            quote(&format!("Authorization: Bearer {}", self.token)),
        );
        for header in &request.headers {
            if header.name.eq_ignore_ascii_case("authorization")
                || header.name.is_empty()
                || !header.name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                || header.value.contains(['\r', '\n', '\0'])
            {
                return Err("publication emitted an invalid HTTP header".into());
            }
            config.push_str(&format!("header = {}\n", quote(&format!("{}: {}", header.name, header.value))));
        }
        let mut child = Command::new("/usr/bin/curl")
            .args([
                "--disable",
                "--silent",
                "--show-error",
                "--noproxy",
                "*",
                "--max-time",
                "60",
                "--max-filesize",
                "16777216",
                "--config",
                "-",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| error.to_string())?;
        child
            .stdin
            .take()
            .ok_or("curl has no configuration input")?
            .write_all(config.as_bytes())
            .map_err(|error| error.to_string())?;
        drop(config);
        let output = child.wait_with_output().map_err(|error| error.to_string())?;
        if !output.status.success() {
            return Err(format!(
                "local publication transport failed: {}",
                String::from_utf8_lossy(&output.stderr).replace(&self.token, "<credential>")
            ));
        }
        let head = read_limited(&scratch.0.join("headers"), 64 * 1024)?;
        let body = read_limited(&scratch.0.join("response"), MAX_RESPONSE)?;
        let head = String::from_utf8(head).map_err(|error| error.to_string())?;
        let head = head
            .split("\r\n\r\n")
            .filter(|part| part.starts_with("HTTP/"))
            .last()
            .ok_or("registry response has no HTTP head")?;
        let mut lines = head.split("\r\n");
        let status = lines
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .ok_or("registry response has no status")?
            .parse::<u16>()
            .map_err(|error| error.to_string())?;
        let headers = lines
            .map(|line| {
                let (name, value) = line.split_once(':').ok_or("registry response has a malformed header")?;
                Ok(Header { name: name.into(), value: value.trim().into() })
            })
            .collect::<Result<Vec<_>, String>>()?;
        if (200..300).contains(&status) {
            self.receipt = Some(json::parse_bytes(&body).map_err(|error| error.to_string())?);
        }
        Ok(vec![
            Response { request: request.id, part: ResponsePart::Head { status, headers } },
            Response { request: request.id, part: ResponsePart::Chunk { bytes: body } },
            Response { request: request.id, part: ResponsePart::End },
        ])
    }
}

fn quote(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

fn read_limited(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    if !file.metadata().map_err(|error| error.to_string())?.is_file() {
        return Err("transport input must be an ordinary file".into());
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes).map_err(|error| error.to_string())?;
    if bytes.len() > limit {
        return Err("transport file exceeds its bounded input limit".into());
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
            "desen-ui-publication-{}-{}",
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
