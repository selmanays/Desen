//! Publication storage and the local distribution endpoint. Product UI and
//! repository binding/deployment workflows are separate consumers.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use desen_core::base::{
    archive::{Archive, Entry},
    json::{self, Json},
    sha256,
};
use desen_core::diag::Severity;
use desen_core::syntax::{
    self,
    document::{Member, Package},
};
use desen_core::value::Value;
use desen_store::{Files, Store};

pub mod http;
mod interface;
mod release;

pub use release::Registration;

pub const MAX_PUBLICATION_BYTES: usize = 16 * 1024 * 1024;

/// The platforms an app build runs on, as a release lookup names them.
pub const PLATFORMS: [&str; 3] = ["web", "macos", "ios"];

/// The platforms in `value`: a list of distinct [`PLATFORMS`].
pub fn platforms(value: &Json) -> Result<Vec<String>, Error> {
    let Json::Array(items) = value else {
        return Err(Error::Invalid("targets must be a list of platforms".into()));
    };
    let mut targets = Vec::new();
    for item in items {
        match item {
            Json::String(name) if PLATFORMS.contains(&name.as_str()) && !targets.contains(name) => {
                targets.push(name.clone());
            }
            _ => {
                return Err(Error::Invalid(format!(
                    "targets name each of {} at most once",
                    PLATFORMS.join(", ")
                )));
            }
        }
    }
    Ok(targets)
}

#[derive(Debug)]
pub enum Error {
    Invalid(String),
    Missing(String),
    Corrupt(String),
    Storage(desen_store::Error),
    Io(std::io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) | Self::Missing(message) | Self::Corrupt(message) => f.write_str(message),
            Self::Storage(error) => error.fmt(f),
            Self::Io(error) => error.fmt(f),
        }
    }
}
impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}
impl From<desen_store::Error> for Error {
    fn from(error: desen_store::Error) -> Self {
        Self::Storage(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Publication {
    pub identity: String,
    pub version: String,
    pub engine: String,
    pub hash: String,
    pub archive: Vec<u8>,
    /// The platforms its release reaches, chosen when it was published;
    /// `None` for a publication that chose none (one made before targets,
    /// or by an operator), which reaches every platform as before.
    pub targets: Option<Vec<String>>,
}

impl Publication {
    pub fn metadata(&self) -> Json {
        let mut members = vec![
            ("identity".into(), Json::String(self.identity.clone())),
            ("version".into(), Json::String(self.version.clone())),
            ("engine".into(), Json::String(self.engine.clone())),
            ("hash".into(), Json::String(self.hash.clone())),
        ];
        if let Some(targets) = &self.targets {
            members
                .push(("targets".into(), Json::Array(targets.iter().cloned().map(Json::String).collect())));
        }
        Json::Object(members)
    }

    /// Whether its release reaches an app build on `platform`.
    pub fn reaches(&self, platform: &str) -> bool {
        self.targets.as_ref().is_none_or(|targets| targets.iter().any(|target| target == platform))
    }

    fn from_files(files: &Files) -> Result<Self, Error> {
        let archive = files
            .get("archive.dsnpkg")
            .ok_or_else(|| Error::Corrupt("publication archive is missing".into()))?
            .clone();
        let metadata = files
            .get("publication.json")
            .ok_or_else(|| Error::Corrupt("publication metadata is missing".into()))?;
        let metadata = json::parse_bytes(metadata).map_err(|error| Error::Corrupt(error.to_string()))?;
        let get = |key: &str| match metadata.get(key) {
            Some(Json::String(text)) => Ok(text.clone()),
            _ => Err(Error::Corrupt(format!("publication {key} is not text"))),
        };
        let targets = metadata
            .get("targets")
            .map(platforms)
            .transpose()
            .map_err(|_| Error::Corrupt("publication targets are invalid".into()))?;
        let result = Self {
            identity: get("identity")?,
            version: get("version")?,
            engine: get("engine")?,
            hash: get("hash")?,
            archive,
            targets,
        };
        if hash(&result.archive) != result.hash {
            return Err(Error::Corrupt("published archive failed its hash check".into()));
        }
        let files = archive_files(&result.archive)?;
        let package = parse(&files)?;
        if identity(&package) != result.identity
            || option(&package, "version") != Some(result.version.as_str())
            || option(&package, "engine") != Some(result.engine.as_str())
        {
            return Err(Error::Corrupt("published archive and metadata disagree".into()));
        }
        Ok(result)
    }

    fn stored_files(&self) -> Files {
        BTreeMap::from([
            ("publication.json".into(), self.metadata().to_text().into_bytes()),
            ("archive.dsnpkg".into(), self.archive.clone()),
        ])
    }
}

/// Publication lifecycle is an operator choice, never inferred from an old release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicationStage {
    Development,
    Stable,
}

pub struct Registry {
    root: PathBuf,
    locks: Mutex<BTreeMap<String, Arc<Mutex<()>>>>,
    stage: PublicationStage,
}

impl Registry {
    pub fn open(root: impl AsRef<Path>) -> Result<Self, Error> {
        Self::open_with_stage(root, PublicationStage::Development)
    }

    /// Stable publication is an explicit operator decision. Ordinary publication
    /// stays below 1.0.0, including when the store contains legacy stable labels.
    pub fn open_with_stage(root: impl AsRef<Path>, stage: PublicationStage) -> Result<Self, Error> {
        fs::create_dir_all(root.as_ref())?;
        if fs::symlink_metadata(root.as_ref())?.file_type().is_symlink() {
            return Err(Error::Invalid("registry root must be an ordinary directory".into()));
        }
        Ok(Self { root: root.as_ref().to_owned(), locks: Mutex::new(BTreeMap::new()), stage })
    }

    fn location(&self, name: &str) -> Result<PathBuf, Error> {
        validate_identity(name)?;
        Ok(self.root.join(hash(name.as_bytes())))
    }

    pub fn get(&self, name: &str, version: Option<&str>) -> Result<Publication, Error> {
        let location = self.location(name)?;
        if !location.exists() {
            return Err(Error::Missing(format!("{name} has not been published")));
        }
        let store = Store::open(location)?;
        let files = if let Some(version) = version {
            parse_version(version)?;
            let revision = store
                .history()?
                .into_iter()
                .find(|revision| revision.label.as_deref() == Some(version))
                .ok_or_else(|| Error::Missing(format!("{name}@{version} has not been published")))?;
            store.read(Some(&revision.id))?
        } else {
            store.read(None)?
        };
        let publication = Publication::from_files(&files)?;
        if publication.identity != name {
            return Err(Error::Corrupt("registry identity does not match its stored package".into()));
        }
        Ok(publication)
    }

    /// Checks a durable publication without treating an empty reserved storage
    /// directory as a published identity. Incomplete history still fails.
    pub fn contains(&self, name: &str) -> Result<bool, Error> {
        let location = self.location(name)?;
        if !location.exists() {
            return Ok(false);
        }
        let Some(store) = Store::open_if_present(location)? else {
            return Ok(false);
        };
        let publication = Publication::from_files(&store.read(None)?)?;
        if publication.identity != name {
            return Err(Error::Corrupt("registry identity does not match its stored package".into()));
        }
        Ok(true)
    }

    pub fn publish(&self, source: &Files) -> Result<Publication, Error> {
        self.publish_if(source, |_| Ok(()))
    }

    /// [`Registry::publish_for`] with no chosen targets: its release
    /// reaches every platform.
    pub fn publish_if(
        &self,
        source: &Files,
        accept: impl FnOnce(&Publication) -> Result<(), Error>,
    ) -> Result<Publication, Error> {
        self.publish_for(source, None, accept)
    }

    /// Checks the final immutable payload against the caller's delivery
    /// boundary before making a publication durable. The current publication,
    /// callback and commit share an identity lock across instances and processes.
    /// `targets`, when given, are the platforms its release reaches.
    pub fn publish_for(
        &self,
        source: &Files,
        targets: Option<&[String]>,
        accept: impl FnOnce(&Publication) -> Result<(), Error>,
    ) -> Result<Publication, Error> {
        if let Some(targets) = targets {
            platforms(&Json::Array(targets.iter().cloned().map(Json::String).collect()))?;
        }
        validate_source(source)?;
        let mut files = source.clone();
        let mut package = parse(&files)?;
        canonical(&package, &files)?;
        let name = identity(&package);
        validate_identity(&name)?;
        let lock = {
            let mut locks =
                self.locks.lock().map_err(|_| Error::Invalid("registry lock was interrupted".into()))?;
            locks.entry(name.clone()).or_insert_with(|| Arc::new(Mutex::new(()))).clone()
        };
        let _lock = lock.lock().map_err(|_| Error::Invalid("publication lock was interrupted".into()))?;
        self.vendor(&mut files, &package)?;
        package = parse(&files)?;
        let required = desen_core::check::required_engine(package.language);
        set_option(&mut package, "engine", &required);
        update_sources(&package, &mut files);
        validate_package(&files, 0)?;
        let app = option(&package, "entry").is_some();
        if !app
            && (package.contract.is_some()
                || !package.samples.is_empty()
                || package.screens().next().is_some())
        {
            return Err(Error::Invalid("D6112: publishing a library requires no screen, contract or samples; choose an entry to publish an app".into()));
        }
        let _publication_lock = desen_store::lock_directory(
            &self.root,
            &format!(".publication-locks/{}", hash(name.as_bytes())),
        )?;
        let location = self.location(&name)?;
        if !location.exists() {
            fs::create_dir(&location)?;
        }
        let mut store =
            if location.join("history/index.json").exists() { Some(Store::open(&location)?) } else { None };
        let latest = store.as_ref().map(|store| Publication::from_files(&store.read(None)?)).transpose()?;
        let mut previous_version = None;
        if let Some(store) = &store {
            for revision in store.history()? {
                let Some(version) = revision.label.as_deref() else { continue };
                let parsed = parse_version(version)?;
                let belongs = (parsed.0 == 0) == (self.stage == PublicationStage::Development);
                if belongs && previous_version.as_ref().is_none_or(|(_, best, _)| parsed > *best) {
                    previous_version = Some((version.to_owned(), parsed, revision.id.clone()));
                }
            }
        }
        let version =
            if let (Some(latest), Some((previous_version, _, revision))) = (&latest, previous_version) {
                let selected = store
                    .as_ref()
                    .filter(|store| store.receipt().id != revision)
                    .map(|store| Publication::from_files(&store.read(Some(&revision))?))
                    .transpose()?;
                let previous_files = archive_files(&selected.as_ref().unwrap_or(latest).archive)?;
                let previous = parse(&previous_files)?;
                let bump = interface::compare(&previous, &previous_files, &package, &files)?;
                next_version(&previous_version, bump)?
            } else {
                match self.stage {
                    PublicationStage::Development => "0.1.0",
                    PublicationStage::Stable => "1.0.0",
                }
                .into()
            };
        set_option(&mut package, "version", &version);
        update_sources(&package, &mut files);
        validate_source(&files)?;
        let archive =
            Archive::from_entries(files.into_iter().map(|(path, bytes)| Entry { path, bytes }).collect())
                .map_err(|error| Error::Invalid(error.to_string()))?
                .to_bytes();
        let publication = Publication {
            identity: name,
            version: version.clone(),
            engine: option(&package, "engine").unwrap_or_default().into(),
            hash: hash(&archive),
            archive,
            targets: targets.map(<[String]>::to_vec),
        };
        accept(&publication)?;
        let snapshot = publication.stored_files();
        let time = timestamp()?;
        if let Some(store) = &mut store {
            let expected = store.receipt().id.clone();
            store.write(&expected, &snapshot, Some(&version), time)?;
        } else {
            Store::create_named(&location, "publication", &snapshot, &version, time)?;
        }
        Ok(publication)
    }

    fn vendor(&self, files: &mut Files, package: &Package) -> Result<(), Error> {
        let mut pins = Vec::new();
        if let Some(uses) = &package.manifest.uses {
            for pin in &uses.entries {
                pins.push((format!("packages/{}/", pin.alias), pin.pin.clone(), true));
            }
        }
        for (_, tree) in package.source_trees() {
            for thing in &tree.things {
                if let Some(Value::Text(pin)) = thing
                    .property("structure.package.source")
                    .or_else(|| thing.property("structure.package"))
                    .map(|member| &member.value)
                {
                    pins.push((format!("embedded/{pin}/"), pin.to_string(), false));
                }
            }
        }
        for (prefix, pin, library) in pins {
            let (name, version) =
                pin.rsplit_once('@').ok_or_else(|| Error::Invalid(format!("D6107: invalid pin {pin}")))?;
            let publication = self.get(name, Some(version)).map_err(|error| {
                Error::Invalid(format!("D6111: cannot verify pinned publication {pin}: {error}"))
            })?;
            let target = archive_files(&publication.archive)?;
            let document = parse(&target)?;
            if document.language > package.language
                || package.language.saturating_sub(document.language) > 1
                || (library && option(&document, "entry").is_some())
            {
                return Err(Error::Invalid(format!("D6108: {pin} cannot be used by this package")));
            }
            let existing = files
                .iter()
                .filter_map(|(path, bytes)| {
                    path.strip_prefix(&prefix).map(|relative| (relative.to_owned(), bytes.clone()))
                })
                .collect::<Files>();
            if !existing.is_empty() && existing != target {
                return Err(Error::Invalid(format!("D6111: vendored bytes differ from {pin}")));
            }
            if existing.is_empty() {
                for (path, bytes) in target {
                    files.insert(format!("{prefix}{path}"), bytes);
                }
            }
        }
        Ok(())
    }
}

pub fn archive_files(bytes: &[u8]) -> Result<Files, Error> {
    Archive::read(bytes)
        .map(|archive| {
            archive.entries().iter().map(|entry| (entry.path.clone(), entry.bytes.clone())).collect()
        })
        .map_err(|error| Error::Corrupt(error.to_string()))
}

fn hash(bytes: &[u8]) -> String {
    sha256::to_hex(&sha256::sha256(bytes))
}
fn identity(package: &Package) -> String {
    format!("{}/{}", package.manifest.owner, package.manifest.name)
}

fn validate_identity(name: &str) -> Result<(), Error> {
    let parts = name.split('/').collect::<Vec<_>>();
    if parts.len() != 2
        || parts.iter().any(|part| {
            part.is_empty()
                || part.len() > 64
                || part.starts_with('-')
                || part.ends_with('-')
                || part.contains("--")
                || !part.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        })
    {
        return Err(Error::Invalid(
            "package identity must be owner/name using lowercase letters, digits and single hyphens".into(),
        ));
    }
    Ok(())
}

fn validate_source(files: &Files) -> Result<(), Error> {
    let mut size = 0usize;
    for (path, bytes) in files {
        if !desen_core::base::archive::is_valid_path(path) {
            return Err(Error::Invalid(format!("invalid publication file path {path}")));
        }
        size = size.saturating_add(path.len()).saturating_add(bytes.len());
        if size > MAX_PUBLICATION_BYTES {
            return Err(Error::Invalid("publication source exceeds the 16 MiB request budget".into()));
        }
    }
    Ok(())
}

fn parse(files: &Files) -> Result<Package, Error> {
    let values = files.iter().map(|(path, bytes)| (path.clone(), bytes.clone())).collect::<Vec<_>>();
    let (package, diagnostics) = syntax::parse_package(&values);
    if let Some(error) = diagnostics.iter().find(|diagnostic| diagnostic.severity == Severity::Error) {
        return Err(Error::Invalid(format!("{}: {}: {}", error.file, error.code, error.message)));
    }
    package.ok_or_else(|| Error::Invalid("package manifest is missing".into()))
}

fn canonical(package: &Package, files: &Files) -> Result<(), Error> {
    let canonical = syntax::format_package(package);
    if canonical.is_empty() {
        return Err(Error::Invalid("D6204: the package cannot be printed".into()));
    }
    for (path, text) in canonical {
        if files.get(&path).map(Vec::as_slice) != Some(text.as_bytes()) {
            return Err(Error::Invalid(format!(
                "D6201: {path} must use canonical Desen text before publication"
            )));
        }
    }
    Ok(())
}

fn validate_package(files: &Files, depth: usize) -> Result<(), Error> {
    if depth > 8 {
        return Err(Error::Invalid("D6108: vendoring is nested more than eight levels".into()));
    }
    let values = files.iter().map(|(path, bytes)| (path.clone(), bytes.clone())).collect::<Vec<_>>();
    let (_, diagnostics) = desen_core::check::check_files(&values);
    if let Some(error) = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.severity == Severity::Error && diagnostic.code.starts_with('D'))
    {
        return Err(Error::Invalid(format!("{}: {}: {}", error.file, error.code, error.message)));
    }
    let folder = syntax::folder::read_folder(
        values
            .into_iter()
            .map(|(path, bytes)| {
                let content = syntax::document::Content::from_bytes(&path, bytes);
                (path, content)
            })
            .collect(),
        &[],
    );
    for vendored in folder.dependencies.values().chain(folder.embedded.values()) {
        let files = vendored
            .files
            .iter()
            .map(|(path, content)| {
                let bytes = content
                    .bytes()
                    .ok_or_else(|| Error::Invalid(format!("{path}: publication file has no bytes")))?;
                Ok((path.clone(), bytes.to_vec()))
            })
            .collect::<Result<Files, Error>>()?;
        validate_package(&files, depth + 1)?;
    }
    Ok(())
}

fn option<'a>(package: &'a Package, key: &str) -> Option<&'a str> {
    package.manifest.options.iter().find(|(name, _)| name == key).and_then(|(_, member)| {
        match &member.value {
            Value::Text(value) | Value::Symbol(value) => Some(&**value),
            _ => None,
        }
    })
}

fn set_option(package: &mut Package, key: &str, text: &str) {
    if let Some((_, member)) = package.manifest.options.iter_mut().find(|(name, _)| name == key) {
        member.value = Value::Text(text.into());
    } else {
        package.manifest.options.push((key.into(), Member::new(Value::Text(text.into()))));
    }
}

fn update_sources(package: &Package, files: &mut Files) {
    for (path, text) in syntax::format_package(package) {
        files.insert(path, text.into_bytes());
    }
}

fn timestamp() -> Result<u64, Error> {
    u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| Error::Invalid(error.to_string()))?
            .as_millis(),
    )
    .map_err(|_| Error::Invalid("publication timestamp exceeds its integer range".into()))
}

fn parse_version(text: &str) -> Result<(u64, u64, u64), Error> {
    let parts = text.split('.').collect::<Vec<_>>();
    if parts.len() != 3
        || parts.iter().any(|part| {
            part.is_empty()
                || (part.len() > 1 && part.starts_with('0'))
                || !part.bytes().all(|byte| byte.is_ascii_digit())
        })
    {
        return Err(Error::Invalid("package version must be MAJOR.MINOR.PATCH".into()));
    }
    let number = |part: &str| {
        part.parse::<u64>().map_err(|_| Error::Invalid("package version component is out of range".into()))
    };
    Ok((number(parts[0])?, number(parts[1])?, number(parts[2])?))
}

fn next_version(text: &str, bump: interface::Bump) -> Result<String, Error> {
    let (major, minor, patch) = parse_version(text)?;
    let overflow = || Error::Invalid("package version is exhausted".into());
    Ok(match bump {
        interface::Bump::Major if major == 0 => {
            format!("0.{}.0", minor.checked_add(1).ok_or_else(overflow)?)
        }
        interface::Bump::Major => format!("{}.0.0", major.checked_add(1).ok_or_else(overflow)?),
        interface::Bump::Minor => format!("{major}.{}.0", minor.checked_add(1).ok_or_else(overflow)?),
        interface::Bump::Patch => format!("{major}.{minor}.{}", patch.checked_add(1).ok_or_else(overflow)?),
    })
}
