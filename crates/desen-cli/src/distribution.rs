//! Native registry distribution (09 §7–11). Published bytes and developer
//! bindings are verified before an exclusively claimed filesystem update.

use std::collections::BTreeSet;
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use desen_core::base::{
    archive::Archive,
    base64,
    json::{self, Json},
    sha256::{sha256, to_hex},
};

#[allow(unsafe_code)]
pub mod filesystem;
#[cfg(any(target_os = "macos", target_os = "linux"))]
#[allow(unsafe_code)]
mod transport;

pub const PULL_USAGE: &str =
    "desen pull [owner/name] [--package <dir>] [--registry <URL>] [--bindings <file>]";
pub const REGISTER_USAGE: &str = "desen register [--package <dir>] [--registry <URL>] [--bindings <file>]";
pub const RESPONSE_LIMIT: usize = 256 * 1024 * 1024;
const FILE_LIMIT: usize = 64 * 1024 * 1024;
const BINDING_LIMIT: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Usage(String),
    Failed(String),
}

impl Error {
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Usage(_) => 2,
            Self::Failed(_) => 1,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Usage(message) | Self::Failed(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for Error {}

impl From<String> for Error {
    fn from(message: String) -> Self {
        Self::Failed(message)
    }
}

impl From<&str> for Error {
    fn from(message: &str) -> Self {
        Self::Failed(message.into())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    pub identity: Option<String>,
    pub package: Option<PathBuf>,
    pub bindings: Option<PathBuf>,
    pub registry: Option<String>,
}

/// Options may precede or follow the pull identity.
pub fn parse_args(command: &str, args: &[String]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if matches!(arg.as_str(), "--package" | "--bindings" | "--registry") {
            let value = rest.next().filter(|value| !value.is_empty() && !value.starts_with('-'));
            let value = value.ok_or_else(|| {
                format!(
                    "{arg} needs {}",
                    match arg.as_str() {
                        "--registry" => "a URL",
                        "--package" => "a package directory",
                        _ => "a file",
                    }
                )
            })?;
            let repeated = match arg.as_str() {
                "--package" => options.package.replace(PathBuf::from(value)).is_some(),
                "--bindings" => options.bindings.replace(PathBuf::from(value)).is_some(),
                _ => options.registry.replace(value.clone()).is_some(),
            };
            if repeated {
                return Err(format!("{arg} may be given once"));
            }
        } else if command == "pull" && !arg.starts_with('-') && options.identity.is_none() {
            options.identity = Some(arg.clone());
        } else {
            return Err("invalid arguments".into());
        }
    }
    Ok(options)
}

/// Transport is separate from verification so native hosts and tests use
/// exactly the same package, bindings and filesystem checks.
pub trait Transport {
    fn send(&mut self, request: &Request) -> Result<Response, String>;
}

#[derive(Debug, Clone)]
pub struct Request {
    pub url: String,
    /// `None` is GET; a body is a JSON POST.
    pub body: Option<String>,
    pub token: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

pub fn run(command: &str, options: &Options, cwd: &Path) -> Result<String, Error> {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let mut transport = transport::Native::new()?;
        let token = std::env::var("DESEN_REGISTRY_TOKEN").ok();
        run_with_transport(command, options, cwd, token.as_deref(), &mut transport)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = (command, options, cwd);
        Err("native registry transport is supported on macOS and Linux".into())
    }
}

pub fn run_with_transport(
    command: &str,
    options: &Options,
    cwd: &Path,
    token: Option<&str>,
    transport: &mut impl Transport,
) -> Result<String, Error> {
    let configured = options.registry.clone().or_else(|| std::env::var("DESEN_REGISTRY").ok());
    let registry =
        registry_url(configured.as_deref().unwrap_or("https://desen.run/")).map_err(Error::Usage)?;
    let cwd = fs::canonicalize(cwd).map_err(|error| Error::Usage(error.to_string()))?;
    match command {
        "pull" => pull(options, &cwd, &registry, transport),
        "register" => register(options, &cwd, &registry, token, transport),
        _ => Err(Error::Usage("unknown distribution command".into())),
    }
}

fn registry_url(text: &str) -> Result<String, String> {
    let invalid = || "invalid registry URL".to_string();
    if text.chars().any(|ch| ch.is_whitespace() || ch.is_control()) || text.contains(['?', '#', '\\']) {
        return Err(invalid());
    }
    let (scheme, after) = text.split_once("://").ok_or_else(invalid)?;
    let authority = after.split('/').next().unwrap_or_default();
    if authority.is_empty() || authority.contains(['@', '%']) {
        return Err(invalid());
    }
    let (host, port) = if authority.starts_with('[') {
        let end = authority.find(']').ok_or_else(invalid)?;
        let host = &authority[..=end];
        if host[1..host.len() - 1].parse::<std::net::Ipv6Addr>().is_err() {
            return Err(invalid());
        }
        (host, &authority[end + 1..])
    } else {
        match authority.split_once(':') {
            Some((host, port)) => (host, &authority[host.len()..host.len() + port.len() + 1]),
            None => (authority, ""),
        }
    };
    if host.is_empty()
        || host.chars().any(|ch| !ch.is_ascii_alphanumeric() && !matches!(ch, '-' | '.' | '[' | ']' | ':'))
        || !port.is_empty()
            && !port.strip_prefix(':').is_some_and(|port| {
                !port.is_empty()
                    && port.bytes().all(|byte| byte.is_ascii_digit())
                    && port.parse::<u16>().is_ok()
            })
    {
        return Err(invalid());
    }
    if !scheme.eq_ignore_ascii_case("https")
        && !(scheme.eq_ignore_ascii_case("http")
            && (host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "[::1]"))
    {
        return Err("registry must use HTTPS or loopback HTTP".into());
    }
    Ok(if text.ends_with('/') { text.into() } else { format!("{text}/") })
}

fn identity_valid(identity: &str) -> bool {
    let Some((owner, name)) = identity.split_once('/') else { return false };
    [owner, name].iter().all(|part| {
        !part.is_empty()
            && part.split('-').all(|word| {
                !word.is_empty()
                    && word.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
            })
    })
}

fn field<'a>(value: &'a Json, name: &str) -> Result<&'a str, String> {
    match value.get(name) {
        Some(Json::String(text)) => Ok(text),
        _ => Err(format!("missing or invalid registry field `{name}`")),
    }
}

fn request(
    transport: &mut impl Transport,
    url: String,
    body: Option<Json>,
    token: Option<&str>,
) -> Result<Json, String> {
    let response = transport.send(&Request {
        url,
        body: body.map(|body| body.to_text()),
        token: token.map(str::to_string),
    })?;
    if response.body.len() > RESPONSE_LIMIT {
        return Err("registry response too large".into());
    }
    if (300..400).contains(&response.status) {
        return Err("registry redirects are not allowed".into());
    }
    let value = json::parse_bytes(&response.body).map_err(|error| error.to_string())?;
    if !(200..300).contains(&response.status) {
        return Err(field(&value, "error")
            .map(str::to_string)
            .unwrap_or_else(|_| format!("registry returned {}", response.status)));
    }
    Ok(value)
}

type Files = Vec<(String, Vec<u8>)>;

fn operation(operation: &str, files: &Files, bindings: Option<&str>) -> Result<Json, String> {
    let mut fields = vec![
        ("operation".into(), Json::String(operation.into())),
        (
            "files".into(),
            Json::Object(
                files
                    .iter()
                    .map(|(path, bytes)| (path.clone(), Json::String(base64::encode(bytes))))
                    .collect(),
            ),
        ),
    ];
    if let Some(bindings) = bindings {
        fields.push(("bindings".into(), Json::String(bindings.into())));
    }
    let output = crate::files::execute(Json::Object(fields).to_text().as_bytes());
    let output = json::parse_bytes(&output).map_err(|error| error.to_string())?;
    if output.get("exit") != Some(&Json::Number(0.0)) {
        return Err(field(&output, "error")
            .map(str::to_string)
            .unwrap_or_else(|_| "the package failed its checker".into()));
    }
    Ok(output)
}

struct Publication {
    files: Files,
    prepared: Json,
    version: String,
}

fn verify(value: &Json, identity: &str) -> Result<Publication, String> {
    let hash = field(value, "hash")?;
    if field(value, "identity")? != identity
        || hash.len() != 64
        || !hash.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err("invalid publication metadata".into());
    }
    let encoded = field(value.get("archive").ok_or("missing publication archive")?, "data")?;
    let bytes = base64::decode(encoded).ok_or("invalid published archive base64")?;
    if bytes.len() > RESPONSE_LIMIT || to_hex(&sha256(&bytes)) != hash {
        return Err("published archive hash mismatch".into());
    }
    let archive = Archive::read(&bytes).map_err(|error| error.to_string())?;
    let mut files = Vec::new();
    let paths: BTreeSet<&str> = archive.entries().iter().map(|entry| entry.path.as_str()).collect();
    for entry in archive.entries() {
        if !safe_path(&entry.path) || entry.bytes.len() > FILE_LIMIT {
            return Err("unsafe package path or package size limit exceeded".into());
        }
        let mut end = 0;
        for part in entry.path.split('/').take(entry.path.split('/').count().saturating_sub(1)) {
            end += part.len();
            if paths.contains(&entry.path[..end]) {
                return Err("archive file/directory collision".into());
            }
            end += 1;
        }
        files.push((entry.path.clone(), entry.bytes.clone()));
    }
    let prepared = operation("bindings", &files, None)?;
    if field(&prepared, "identity")? != identity {
        return Err("published package failed identity verification".into());
    }
    let version = field(value, "version")?;
    if field(&prepared, "version")? != version || field(&prepared, "engine")? != field(value, "engine")? {
        return Err("publication metadata does not match its package".into());
    }
    Ok(Publication { files, prepared, version: version.into() })
}

fn engine_version() -> String {
    let (major, minor, patch) = desen_core::engine::load::ENGINE_VERSION;
    format!("{major}.{minor}.{patch}")
}

fn binding_identity(text: &str) -> Result<String, String> {
    let value = json::parse(text).map_err(|error| error.to_string())?;
    let identity = field(&value, "package")?;
    if value.get("desen") != Some(&Json::Number(1.0)) || !identity_valid(identity) {
        return Err("invalid bindings package identity".into());
    }
    Ok(identity.into())
}

fn exists(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.to_string()),
    }
}

fn absolute(cwd: &Path, path: &Path) -> PathBuf {
    let input = if path.is_absolute() { path.to_path_buf() } else { cwd.join(path) };
    let mut normalized = PathBuf::new();
    for component in input.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            _ => normalized.push(component),
        }
    }
    normalized
}

fn binding_path(directory: &Path) -> Result<PathBuf, String> {
    Ok(directory.parent().ok_or("package must have a parent directory")?.join("bindings.json"))
}

fn ordinary_directory(path: &Path, message: &str) -> Result<(), String> {
    if !fs::symlink_metadata(path).map_err(|error| error.to_string())?.file_type().is_dir() {
        return Err(message.into());
    }
    Ok(())
}

fn discover(given: Option<&Path>, cwd: &Path) -> Result<Option<PathBuf>, Error> {
    if let Some(given) = given {
        return Ok(Some(absolute(cwd, given)));
    }
    if exists(&cwd.join("package.dsn"))? {
        return Ok(Some(cwd.into()));
    }
    let canonical = cwd.join("desen.package");
    if exists(&canonical)? {
        return Ok(Some(canonical));
    }
    let legacy = cwd.join("desen");
    if !exists(&legacy)? {
        return Ok(None);
    }
    ordinary_directory(&legacy, "legacy package parent must be an ordinary directory")
        .map_err(Error::Usage)?;
    let mut found = Vec::new();
    for entry in fs::read_dir(&legacy).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        if !entry.file_type().map_err(|error| error.to_string())?.is_dir() {
            continue;
        }
        let path = entry.path();
        if path.extension().is_some_and(|extension| extension == "desen") {
            found.push(path);
        } else {
            for package in fs::read_dir(&path).map_err(|error| error.to_string())? {
                let package = package.map_err(|error| error.to_string())?;
                if package.file_type().map_err(|error| error.to_string())?.is_dir()
                    && exists(&package.path().join("desen.package"))?
                {
                    found.push(package.path().join("desen.package"));
                }
            }
        }
    }
    match found.len() {
        0 => Ok(None),
        1 => Ok(found.pop()),
        _ => Err(Error::Usage("give one package folder with --package".into())),
    }
}

fn pull_folder(
    identity: &str,
    given: Option<&Path>,
    discovered: Option<PathBuf>,
    cwd: &Path,
) -> Result<PathBuf, Error> {
    if let Some(given) = given {
        let selected = absolute(cwd, given);
        if exists(&selected)? {
            ordinary_directory(&selected, "selected package must be an ordinary directory")
                .map_err(Error::Usage)?;
        }
        return Ok(selected);
    }
    let primary = if exists(&cwd.join("package.dsn"))? { cwd.into() } else { cwd.join("desen.package") };
    let (owner, name) =
        identity.split_once('/').ok_or_else(|| Error::Usage("first pull needs owner/name".into()))?;
    let mut candidates = BTreeSet::from([
        primary.clone(),
        cwd.join("desen").join(owner).join(name).join("desen.package"),
        cwd.join("desen").join(format!("{name}.desen")),
    ]);
    if let Some(discovered) = discovered {
        candidates.insert(discovered);
    }
    let mut matches = Vec::new();
    for candidate in candidates {
        if !exists(&candidate)? {
            continue;
        }
        ordinary_directory(&candidate, "existing package must be an ordinary directory")?;
        let files = read_files(&candidate, false)?;
        let prepared = operation("bindings", &files, None)
            .map_err(|_| "existing package failed verification; its files are preserved")?;
        if field(&prepared, "identity")? == identity {
            matches.push(candidate);
        } else if candidate == primary {
            return Err(Error::Usage(
                "existing source has a different package identity; select another target with --package"
                    .into(),
            ));
        }
    }
    if matches.len() > 1 {
        return Err(Error::Usage(
            "ambiguous existing package copies; select one with --package; their files are preserved".into(),
        ));
    }
    Ok(matches.pop().unwrap_or(primary))
}

fn register(
    options: &Options,
    cwd: &Path,
    registry: &str,
    token: Option<&str>,
    transport: &mut impl Transport,
) -> Result<String, Error> {
    let token = token
        .filter(|token| !token.is_empty() && !token.bytes().any(|byte| byte <= 0x20 || byte == 0x7f))
        .ok_or_else(|| Error::Usage("set DESEN_REGISTRY_TOKEN to register this app build".into()))?;
    let selected = if options.bindings.is_none() || options.package.is_some() {
        discover(options.package.as_deref(), cwd)?
    } else {
        None
    };
    let path = if let Some(path) = &options.bindings {
        absolute(cwd, path)
    } else if let Some(directory) = &selected {
        binding_path(directory)?
    } else {
        let legacy = cwd.join("desen/bindings.json");
        if !exists(&legacy)? {
            return Err(Error::Usage("no package here: give one with --package".into()));
        }
        legacy
    };
    let text = regular_text(&path)?;
    let identity = binding_identity(&text)?;
    if options.package.is_some() {
        let selected = selected.ok_or("no selected package")?;
        ordinary_directory(&selected, "selected package must be an ordinary directory")
            .map_err(Error::Usage)?;
        let prepared = operation("bindings", &read_files(&selected, false)?, None)
            .map_err(|_| "selected package failed verification")?;
        if field(&prepared, "identity")? != identity {
            return Err(Error::Usage("bindings package identity differs from the selected source".into()));
        }
    }
    let engine = engine_version();
    let result = request(
        transport,
        format!("{registry}v1/builds"),
        Some(Json::Object(vec![
            ("identity".into(), Json::String(identity.clone())),
            ("engine".into(), Json::String(engine.clone())),
            ("bindings".into(), Json::String(text.clone())),
        ])),
        Some(token),
    )?;
    if field(&result, "identity")? != identity
        || field(&result, "engine")? != engine
        || field(&result, "bindingsHash")? != to_hex(&sha256(text.as_bytes()))
    {
        return Err("registration metadata does not match this app build".into());
    }
    Ok(format!("{identity} registered for engine {engine}\n"))
}

fn pull(
    options: &Options,
    cwd: &Path,
    registry: &str,
    transport: &mut impl Transport,
) -> Result<String, Error> {
    let mut identity = options.identity.clone();
    let mut binding = options.bindings.as_ref().map(|path| absolute(cwd, path));
    let mut discovered = None;
    if identity.is_none() && binding.is_none() {
        discovered = discover(options.package.as_deref(), cwd)?;
        binding = Some(binding_path(
            discovered.as_deref().ok_or_else(|| Error::Usage("first pull needs owner/name".into()))?,
        )?);
    }
    if identity.is_none()
        && let Some(binding) = &binding
        && exists(binding)?
    {
        identity = Some(binding_identity(&regular_text(binding)?)?);
    }
    let mut identity = identity
        .filter(|identity| identity_valid(identity))
        .ok_or_else(|| Error::Usage("first pull needs owner/name".into()))?;
    let destination = pull_folder(&identity, options.package.as_deref(), discovered, cwd)?;
    let binding = match binding {
        Some(path) => path,
        None => binding_path(&destination)?,
    };
    // Canonicalize existing ancestors as well as normalizing `..`; a binding
    // alias pointing into published source must not enter the atomic update.
    if resolved_path(&binding)?.starts_with(resolved_path(&destination)?) {
        return Err(Error::Usage("bindings must remain outside the published package".into()));
    }
    let has_bindings = exists(&binding)?;
    let binding_text = if has_bindings { Some(regular_text(&binding)?) } else { None };
    if let Some(text) = &binding_text {
        let registered = binding_identity(text)?;
        if identity != registered {
            return Err(Error::Usage("given package identity differs from existing bindings".into()));
        }
        identity = registered;
    }
    let existing = exists(&destination)?;
    if existing != has_bindings {
        return Err(Error::Usage(
            "existing package and bindings must both be present; their files are preserved".into(),
        ));
    }
    let previous = if existing {
        let current = read_files(&destination, false)?;
        let prepared = operation("bindings", &current, None)
            .map_err(|_| "local package changes are preserved; existing package failed verification")?;
        if field(&prepared, "identity")? != identity {
            return Err("local package changes are preserved; existing package failed verification".into());
        }
        let pinned = request(
            transport,
            format!("{registry}v1/packages/{identity}?version={}", percent(field(&prepared, "version")?)),
            None,
            None,
        )?;
        let previous = verify(&pinned, &identity)?.files;
        unchanged(&destination, &previous)?;
        Some(previous)
    } else {
        None
    };
    let value = if let Some(text) = &binding_text {
        request(
            transport,
            format!("{registry}v1/releases"),
            Some(Json::Object(vec![
                ("identity".into(), Json::String(identity.clone())),
                ("engine".into(), Json::String(engine_version())),
                ("bindingsHash".into(), Json::String(to_hex(&sha256(text.as_bytes())))),
            ])),
            None,
        )?
    } else {
        request(transport, format!("{registry}v1/packages/{identity}"), None, None)?
    };
    let publication = verify(&value, &identity)?;
    if let Some(text) = &binding_text {
        operation("check", &publication.files, Some(text))
            .map_err(|_| "released package failed the local deploy check; existing files are preserved")?;
    }
    let output = format!("{identity}@{} → {}\n", publication.version, display_relative(&destination, cwd));
    if previous.as_ref().is_some_and(|previous| previous == &publication.files) {
        return Ok(output);
    }
    if existing {
        reject_working_directory(&destination)?;
    }
    let parent = destination.parent().ok_or("package must have a parent directory")?;
    create_parent(parent)?;
    create_parent(binding.parent().ok_or("bindings must have a parent directory")?)?;
    let name = destination.file_name().ok_or("package must have a directory name")?.to_string_lossy();
    let lock_path = parent.join(format!(".{name}.pull-lock"));
    let _lock = PullLock::claim(lock_path)?;
    let staged = temporary_directory(parent, "pending")?;
    let binding_stage = if existing {
        None
    } else {
        Some(temporary_directory(
            binding.parent().ok_or("bindings must have a parent directory")?,
            "pending-bindings",
        )?)
    };
    let binding_temp = binding_stage.as_ref().map(|directory| directory.join("bindings.json"));
    let result = (|| {
        stage_files(&staged, &publication.files)?;
        if let Some(previous) = &previous {
            update_pull(
                &staged,
                &destination,
                previous,
                &binding,
                binding_text.as_deref().ok_or("missing bindings")?,
            )
        } else {
            let skeleton = publication.prepared.get("bindings").ok_or("missing binding skeleton")?;
            let binding_temp = binding_temp.as_deref().ok_or("missing staged bindings")?;
            write_new(binding_temp, pretty_json(skeleton).as_bytes())?;
            install_pull(&staged, binding_temp, &destination, &binding, &publication.files)
        }
    })();
    let mut result = result;
    if exists(&staged)? {
        if unchanged(&staged, &publication.files).is_ok() {
            let _ = fs::remove_dir_all(&staged);
        } else if let Err(message) = &mut result {
            message.push_str(&format!("; package retained at {}", staged.display()));
        }
    }
    if let Some(directory) = binding_stage {
        let _ = fs::remove_dir_all(directory);
    }
    result?;
    Ok(output)
}

fn percent(text: &str) -> String {
    let mut output = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            output.push(byte as char);
        } else {
            output.push_str(&format!("%{byte:02X}"));
        }
    }
    output
}

fn display_relative(path: &Path, cwd: &Path) -> String {
    if let Ok(path) = path.strip_prefix(cwd) {
        if path.as_os_str().is_empty() { ".".into() } else { path.to_string_lossy().replace('\\', "/") }
    } else {
        path.to_string_lossy().replace('\\', "/")
    }
}

fn resolved_path(path: &Path) -> Result<PathBuf, String> {
    let mut ancestor = path;
    let mut missing = Vec::new();
    while !exists(ancestor)? {
        missing.push(ancestor.file_name().ok_or("invalid destination path")?.to_os_string());
        ancestor = ancestor.parent().ok_or("invalid destination path")?;
    }
    let mut resolved = fs::canonicalize(ancestor).map_err(|error| error.to_string())?;
    for part in missing.into_iter().rev() {
        resolved.push(part);
    }
    Ok(resolved)
}

fn safe_path(path: &str) -> bool {
    desen_core::base::archive::is_valid_path(path)
        && !path.contains(['\\', ':'])
        && !path.chars().any(|ch| ch.is_control())
}

fn open_regular(path: &Path) -> Result<File, String> {
    if !fs::symlink_metadata(path).map_err(|error| error.to_string())?.file_type().is_file() {
        return Err("path must be an ordinary file".into());
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        #[cfg(target_os = "macos")]
        options.custom_flags(0x100); // O_NOFOLLOW
        #[cfg(target_os = "linux")]
        options.custom_flags(0o400000); // O_NOFOLLOW
    }
    let file = options.open(path).map_err(|error| error.to_string())?;
    if !file.metadata().map_err(|error| error.to_string())?.is_file() {
        return Err("path must be an ordinary file".into());
    }
    Ok(file)
}

fn bounded_file(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let file = open_regular(path)?;
    if file.metadata().map_err(|error| error.to_string())?.len() > limit as u64 {
        return Err("file size limit exceeded".into());
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes).map_err(|error| error.to_string())?;
    if bytes.len() > limit {
        return Err("file size limit exceeded".into());
    }
    Ok(bytes)
}

fn regular_text(path: &Path) -> Result<String, String> {
    let bytes =
        bounded_file(path, BINDING_LIMIT).map_err(|error| format!("cannot read bindings: {error}"))?;
    String::from_utf8(bytes).map_err(|_| "bindings are not UTF-8".into())
}

fn read_files(root: &Path, reject_hidden: bool) -> Result<Files, String> {
    ordinary_directory(root, "existing package must be an ordinary directory")?;
    let root = fs::canonicalize(root).map_err(|error| error.to_string())?;
    let mut pending = vec![(root.clone(), String::new())];
    let mut files = Vec::new();
    let mut size = 0usize;
    while let Some((directory, prefix)) = pending.pop() {
        if fs::canonicalize(&directory).map_err(|error| error.to_string())? != directory {
            return Err("package directory changed or contains a symbolic link".into());
        }
        for entry in fs::read_dir(&directory).map_err(|error| error.to_string())? {
            let entry = entry.map_err(|error| error.to_string())?;
            let name = entry.file_name();
            if name.as_encoded_bytes().first() == Some(&b'.') {
                if reject_hidden {
                    return Err("local hidden package files are preserved; move them outside the package before pulling".into());
                }
                continue;
            }
            let name = name.to_str().ok_or("package name is not UTF-8")?;
            let path = if prefix.is_empty() { name.into() } else { format!("{prefix}/{name}") };
            if !safe_path(&path) {
                return Err("invalid package path".into());
            }
            let kind = entry.file_type().map_err(|error| error.to_string())?;
            if kind.is_dir() {
                pending.push((entry.path(), path));
            } else if kind.is_file() {
                let full = entry.path();
                if fs::canonicalize(&full).map_err(|error| error.to_string())? != full {
                    return Err("package file changed or contains a symbolic link".into());
                }
                let bytes = bounded_file(&full, FILE_LIMIT)?;
                size = size.checked_add(bytes.len()).ok_or("package size limit exceeded")?;
                if size > RESPONSE_LIMIT {
                    return Err("package size limit exceeded".into());
                }
                files.push((path, bytes));
            } else {
                return Err("package contains a nonregular file; its files are preserved".into());
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

fn unchanged(directory: &Path, previous: &Files) -> Result<(), String> {
    if &read_files(directory, true)? != previous {
        return Err("local package changes are preserved; restore the published copy before pulling".into());
    }
    Ok(())
}

fn create_parent(path: &Path) -> Result<(), String> {
    if exists(path)? {
        ordinary_directory(path, "package parent must be an ordinary directory")
    } else {
        fs::create_dir_all(path).map_err(|error| error.to_string())
    }
}

static NEXT_TEMPORARY: AtomicU64 = AtomicU64::new(0);

fn temporary_directory(parent: &Path, prefix: &str) -> Result<PathBuf, String> {
    loop {
        let next = NEXT_TEMPORARY.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(".{prefix}-{}-{next}", std::process::id()));
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.to_string()),
        }
    }
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file =
        OpenOptions::new().write(true).create_new(true).open(path).map_err(|error| error.to_string())?;
    file.write_all(bytes).map_err(|error| error.to_string())
}

fn stage_files(staging: &Path, files: &Files) -> Result<(), String> {
    for (path, bytes) in files {
        let target = staging.join(path);
        fs::create_dir_all(target.parent().ok_or("invalid package path")?)
            .map_err(|error| error.to_string())?;
        write_new(&target, bytes)?;
    }
    Ok(())
}

struct PullLock {
    path: PathBuf,
    _file: File,
    metadata: Metadata,
}

impl PullLock {
    fn claim(path: PathBuf) -> Result<Self, String> {
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|error| format!("cannot claim package pull lock: {error}"))?;
        let metadata = file.metadata().map_err(|error| error.to_string())?;
        Ok(Self { path, _file: file, metadata })
    }
}

impl Drop for PullLock {
    fn drop(&mut self) {
        if fs::symlink_metadata(&self.path).is_ok_and(|metadata| same_file(&metadata, &self.metadata)) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn same_file(a: &Metadata, b: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        a.dev() == b.dev() && a.ino() == b.ino()
    }
    #[cfg(not(unix))]
    {
        let _ = (a, b);
        false
    }
}

fn install_pull(
    staging: &Path,
    binding_temp: &Path,
    destination: &Path,
    binding: &Path,
    files: &Files,
) -> Result<(), String> {
    unchanged(staging, files)?;
    let bytes = bounded_file(binding_temp, BINDING_LIMIT)?;
    let metadata = fs::symlink_metadata(binding_temp).map_err(|error| error.to_string())?;
    // The binding temp lives on the binding target's own filesystem.
    fs::hard_link(binding_temp, binding).map_err(|error| error.to_string())?;
    if let Err(error) = filesystem::exclusive(staging, destination) {
        if fs::symlink_metadata(binding).is_ok_and(|current| same_file(&current, &metadata))
            && bounded_file(binding, BINDING_LIMIT).is_ok_and(|current| current == bytes)
        {
            let _ = fs::remove_file(binding);
        }
        return Err(error);
    }
    Ok(())
}

fn reject_working_directory(destination: &Path) -> Result<(), String> {
    let directory = fs::canonicalize(destination).map_err(|error| error.to_string())?;
    let working = std::env::current_dir().and_then(fs::canonicalize).map_err(|error| error.to_string())?;
    if working.starts_with(directory) {
        return Err("cannot replace the process working directory or its ancestor; run from the parent repository using --package to select the source".into());
    }
    Ok(())
}

fn check_binding_unchanged(binding: &Path, text: &str) -> Result<(), String> {
    if regular_text(binding)? != text {
        return Err("bindings changed during pull; retry after registering them".into());
    }
    Ok(())
}

fn update_pull(
    staging: &Path,
    destination: &Path,
    previous: &Files,
    binding: &Path,
    text: &str,
) -> Result<(), String> {
    update_pull_with(staging, destination, previous, binding, text, || Ok(()))
}

fn update_pull_with(
    staging: &Path,
    destination: &Path,
    previous: &Files,
    binding: &Path,
    text: &str,
    after_exchange: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    reject_working_directory(destination)?;
    unchanged(destination, previous)?;
    check_binding_unchanged(binding, text)?;
    let files = read_files(staging, true)?;
    let old_metadata = fs::symlink_metadata(destination).map_err(|error| error.to_string())?;
    let new_metadata = fs::symlink_metadata(staging).map_err(|error| error.to_string())?;
    // One native operation exchanges two complete directories. An interruption
    // leaves a complete old or new package at the public source name.
    filesystem::exchange(staging, destination)?;
    let result = (|| {
        after_exchange()?;
        if !fs::symlink_metadata(staging).is_ok_and(|current| same_file(&current, &old_metadata))
            || !fs::symlink_metadata(destination).is_ok_and(|current| same_file(&current, &new_metadata))
        {
            return Err("package directory changed during pull".into());
        }
        check_binding_unchanged(binding, text)?;
        unchanged(staging, previous)?;
        unchanged(destination, &files)
    })();
    if let Err(mut error) = result {
        if fs::symlink_metadata(destination).is_ok_and(|current| same_file(&current, &new_metadata))
            && fs::symlink_metadata(staging).is_ok_and(|current| same_file(&current, &old_metadata))
            && filesystem::exchange(staging, destination).is_ok()
        {
            if unchanged(staging, &files).is_err() {
                error.push_str(&format!("; concurrent package changes retained at {}", staging.display()));
            }
        } else {
            error.push_str(&format!("; previous package retained at {}", staging.display()));
        }
        return Err(error);
    }
    fs::remove_dir_all(staging).map_err(|error| {
        format!("updated package; previous package retained at {}: {error}", staging.display())
    })
}

fn pretty_json(value: &Json) -> String {
    fn write(value: &Json, level: usize, output: &mut String) {
        match value {
            Json::Object(fields) if !fields.is_empty() => {
                output.push_str("{\n");
                for (index, (name, value)) in fields.iter().enumerate() {
                    output.push_str(&"  ".repeat(level + 1));
                    output.push_str(&Json::String(name.clone()).to_text());
                    output.push_str(": ");
                    write(value, level + 1, output);
                    output.push_str(if index + 1 == fields.len() { "\n" } else { ",\n" });
                }
                output.push_str(&"  ".repeat(level));
                output.push('}');
            }
            Json::Array(items) if !items.is_empty() => {
                output.push_str("[\n");
                for (index, item) in items.iter().enumerate() {
                    output.push_str(&"  ".repeat(level + 1));
                    write(item, level + 1, output);
                    output.push_str(if index + 1 == items.len() { "\n" } else { ",\n" });
                }
                output.push_str(&"  ".repeat(level));
                output.push(']');
            }
            _ => output.push_str(&value.to_text()),
        }
    }
    let mut output = String::new();
    write(value, 0, &mut output);
    output.push('\n');
    output
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let parent = std::env::temp_dir();
            Self(temporary_directory(&parent, name).unwrap())
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn failed_update_restores_the_previous_source_and_exact_bindings() {
        let root = Scratch::new("desen-native-rollback");
        let destination = root.0.join("desen.package");
        fs::create_dir_all(destination.join("pages")).unwrap();
        let previous = vec![
            ("package.dsn".into(), b"old package".to_vec()),
            ("pages/home.dsn".into(), b"old drawing".to_vec()),
        ];
        for (path, bytes) in &previous {
            fs::write(destination.join(path), bytes).unwrap();
        }
        let binding = root.0.join("bindings.json");
        fs::write(&binding, "exact developer bindings\n").unwrap();
        let result = update_pull(
            &root.0.join("missing-stage"),
            &destination,
            &previous,
            &binding,
            "exact developer bindings\n",
        );
        assert!(result.is_err());
        assert_eq!(read_files(&destination, false).unwrap(), previous);
        assert_eq!(fs::read_to_string(&binding).unwrap(), "exact developer bindings\n");
        assert_eq!(fs::read_dir(&root.0).unwrap().count(), 2);
    }

    #[test]
    fn install_does_not_replace_a_concurrently_claimed_binding_or_empty_directory() {
        for binding_claimed in [true, false] {
            let root = Scratch::new("desen-native-exclusive");
            let staging = root.0.join("pending");
            fs::create_dir(&staging).unwrap();
            let files = vec![("package.dsn".into(), b"new package".to_vec())];
            stage_files(&staging, &files).unwrap();
            let temp = root.0.join("pending-bindings.json");
            fs::write(&temp, "new bindings").unwrap();
            let destination = root.0.join("desen.package");
            let binding = root.0.join("bindings.json");
            if binding_claimed {
                fs::write(&binding, "developer bindings").unwrap();
            } else {
                fs::create_dir(&destination).unwrap();
            }
            assert!(install_pull(&staging, &temp, &destination, &binding, &files).is_err());
            if binding_claimed {
                assert!(!destination.exists());
                assert_eq!(fs::read_to_string(&binding).unwrap(), "developer bindings");
            } else {
                assert_eq!(fs::read_dir(&destination).unwrap().count(), 0);
                assert!(!binding.exists());
            }
        }
    }

    #[test]
    fn replacing_the_real_process_working_directory_or_its_ancestor_is_refused() {
        let cwd = fs::canonicalize(std::env::current_dir().unwrap()).unwrap();
        assert!(reject_working_directory(&cwd).unwrap_err().contains("parent repository using --package"));
        assert!(reject_working_directory(cwd.parent().unwrap()).is_err());
        #[cfg(unix)]
        {
            let root = Scratch::new("desen-native-cwd-alias");
            let alias = root.0.join("alias");
            std::os::unix::fs::symlink(&cwd, &alias).unwrap();
            assert!(reject_working_directory(&alias).is_err());
        }
    }

    #[test]
    fn a_failure_after_the_atomic_exchange_restores_the_original_directory() {
        let root = Scratch::new("desen-native-swap-rollback");
        let destination = root.0.join("desen.package");
        fs::create_dir(&destination).unwrap();
        let staging = root.0.join("pending");
        fs::create_dir(&staging).unwrap();
        let old = vec![("package.dsn".into(), b"old package".to_vec())];
        let new = vec![("package.dsn".into(), b"new package".to_vec())];
        stage_files(&destination, &old).unwrap();
        stage_files(&staging, &new).unwrap();
        let old_metadata = fs::symlink_metadata(&destination).unwrap();
        let binding = root.0.join("bindings.json");
        fs::write(&binding, "developer bindings").unwrap();
        let result = update_pull_with(&staging, &destination, &old, &binding, "developer bindings", || {
            Err("injected failure".into())
        });
        assert!(result.unwrap_err().contains("injected failure"));
        assert!(same_file(&old_metadata, &fs::symlink_metadata(&destination).unwrap()));
        assert_eq!(read_files(&destination, true).unwrap(), old);
        assert_eq!(read_files(&staging, true).unwrap(), new);
    }

    #[test]
    fn failed_rollback_keeps_the_old_package_and_a_concurrent_user_directory() {
        let root = Scratch::new("desen-native-swap-retained");
        let destination = root.0.join("desen.package");
        fs::create_dir(&destination).unwrap();
        let staging = root.0.join("pending");
        fs::create_dir(&staging).unwrap();
        let old = vec![("package.dsn".into(), b"old package".to_vec())];
        let new = vec![("package.dsn".into(), b"new package".to_vec())];
        stage_files(&destination, &old).unwrap();
        stage_files(&staging, &new).unwrap();
        let binding = root.0.join("bindings.json");
        fs::write(&binding, "developer bindings").unwrap();
        let user_saved = root.0.join("user-saved-package");
        let result = update_pull_with(&staging, &destination, &old, &binding, "developer bindings", || {
            fs::rename(&destination, &user_saved).unwrap();
            fs::create_dir(&destination).unwrap();
            fs::write(destination.join("user.dsn"), "user data").unwrap();
            Err("injected failure".into())
        });
        assert!(result.unwrap_err().contains("previous package retained"));
        assert_eq!(read_files(&staging, true).unwrap(), old);
        assert_eq!(read_files(&user_saved, true).unwrap(), new);
        assert_eq!(fs::read_to_string(destination.join("user.dsn")).unwrap(), "user data");
        assert!(unchanged(&staging, &new).is_err());
    }

    #[test]
    fn a_binding_edit_after_exchange_rolls_back_source_and_preserves_the_edit() {
        let root = Scratch::new("desen-native-swap-binding");
        let destination = root.0.join("desen.package");
        fs::create_dir(&destination).unwrap();
        let staging = root.0.join("pending");
        fs::create_dir(&staging).unwrap();
        let old = vec![("package.dsn".into(), b"old package".to_vec())];
        let new = vec![("package.dsn".into(), b"new package".to_vec())];
        stage_files(&destination, &old).unwrap();
        stage_files(&staging, &new).unwrap();
        let binding = root.0.join("bindings.json");
        fs::write(&binding, "developer bindings").unwrap();
        let result = update_pull_with(&staging, &destination, &old, &binding, "developer bindings", || {
            fs::write(&binding, "edited developer bindings").unwrap();
            Ok(())
        });
        assert!(result.unwrap_err().contains("bindings changed during pull"));
        assert_eq!(read_files(&destination, true).unwrap(), old);
        assert_eq!(fs::read_to_string(&binding).unwrap(), "edited developer bindings");
    }

    #[test]
    fn concurrent_source_edits_survive_a_rollback_in_the_retained_directory() {
        let root = Scratch::new("desen-native-swap-edits");
        let destination = root.0.join("desen.package");
        fs::create_dir(&destination).unwrap();
        let staging = root.0.join("pending");
        fs::create_dir(&staging).unwrap();
        let old = vec![("package.dsn".into(), b"old package".to_vec())];
        let new = vec![("package.dsn".into(), b"new package".to_vec())];
        stage_files(&destination, &old).unwrap();
        stage_files(&staging, &new).unwrap();
        let binding = root.0.join("bindings.json");
        fs::write(&binding, "developer bindings").unwrap();
        let result = update_pull_with(&staging, &destination, &old, &binding, "developer bindings", || {
            fs::write(destination.join("package.dsn"), "concurrent user edit").unwrap();
            Err("injected failure".into())
        });
        assert!(result.unwrap_err().contains("concurrent package changes retained"));
        assert_eq!(read_files(&destination, true).unwrap(), old);
        assert_eq!(fs::read_to_string(staging.join("package.dsn")).unwrap(), "concurrent user edit");
        assert!(unchanged(&staging, &new).is_err());
    }

    #[test]
    fn concurrent_readers_always_see_complete_source_files_during_updates() {
        use std::sync::{Arc, Barrier, atomic::AtomicBool};
        let root = Scratch::new("desen-native-swap-visibility");
        let destination = root.0.join("desen.package");
        fs::create_dir(&destination).unwrap();
        let files = |version| {
            vec![
                ("package.dsn".into(), format!("version:{version}").into_bytes()),
                ("pages/home.dsn".into(), format!("version:{version}").into_bytes()),
            ]
        };
        let mut previous = files(0);
        stage_files(&destination, &previous).unwrap();
        let binding = root.0.join("bindings.json");
        fs::write(&binding, "bindings").unwrap();
        let done = Arc::new(AtomicBool::new(false));
        let ready = Arc::new(Barrier::new(2));
        let observer = {
            let destination = destination.clone();
            let done = done.clone();
            let ready = ready.clone();
            std::thread::spawn(move || {
                ready.wait();
                let mut reads = 0;
                while !done.load(Ordering::Acquire) {
                    for path in ["package.dsn", "pages/home.dsn"] {
                        let Ok(bytes) = fs::read(destination.join(path)) else { return false };
                        if !bytes.starts_with(b"version:") {
                            return false;
                        }
                        reads += 1;
                    }
                }
                reads > 0
            })
        };
        ready.wait();
        for version in 1..=32 {
            let staging = root.0.join(format!("pending-{version}"));
            fs::create_dir(&staging).unwrap();
            let new = files(version);
            stage_files(&staging, &new).unwrap();
            update_pull(&staging, &destination, &previous, &binding, "bindings").unwrap();
            previous = new;
        }
        done.store(true, Ordering::Release);
        assert!(observer.join().unwrap());
        assert_eq!(read_files(&destination, true).unwrap(), previous);
    }
}
