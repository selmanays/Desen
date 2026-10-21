//! The release an installed app runs (09 §7.4, §12.8). At open the shell
//! asks the registry which publication is released for its build — the
//! package's identity, the engine and the SHA-256 of its exact
//! `bindings.json` — and, when that is not the archive it has, fetches the
//! archive, checks it and keeps it for the next open. Every shell decides
//! this here; the platforms only carry the two requests and keep the bytes.
//!
//! The core never makes these requests: only the binding adapter builds
//! the core's HTTP (09 §5.4 item 1). They are the shell's own.

use desen_core::base::archive::Archive as PackageArchive;
use desen_core::base::json::{self, Json};
use desen_core::base::sha256::{Digest, sha256, to_hex};
use desen_core::binding::deploy_check;
use desen_core::diag::Diagnostic;
use desen_core::engine::load::{ENGINE_VERSION, load_document};
use desen_core::syntax::document::File;
use desen_core::syntax::{is_pkgref, parse_file};
use desen_core::value::Value;
use desen_frame::Load;

/// The platform an installed app runs on: the registry gives it only a
/// publication that reaches that platform (the targets chosen when it was
/// published).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Web,
    Macos,
    Ios,
}

impl Platform {
    pub fn name(self) -> &'static str {
        match self {
            Platform::Web => "web",
            Platform::Macos => "macos",
            Platform::Ios => "ios",
        }
    }
}

/// The build an installed app is: where it asks, which package it runs,
/// its engine, the developer's exact bindings and its platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Build {
    registry: String,
    identity: String,
    engine: String,
    bindings: Vec<u8>,
    bindings_hash: String,
    platform: Platform,
}

/// One of the shell's own requests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// `true` for a JSON `POST`, `false` for a `GET`.
    pub post: bool,
    pub url: String,
    pub body: Vec<u8>,
}

impl Build {
    /// The build of `bindings` on `platform` asking `registry`: HTTPS, or
    /// plain HTTP to this machine in development (09 §11 item 3). The
    /// identity is the bindings' `package`.
    pub fn new(registry: &str, bindings: Vec<u8>, platform: Platform) -> Result<Build, String> {
        let registry = if registry.ends_with('/') { registry.to_string() } else { format!("{registry}/") };
        let loopback = [
            "http://127.0.0.1:",
            "http://127.0.0.1/",
            "http://localhost:",
            "http://localhost/",
            "http://[::1]",
        ];
        if !(registry.starts_with("https://") || loopback.iter().any(|p| registry.starts_with(p)))
            || registry.contains(['?', '#', '@', '%'])
        {
            return Err(format!("{registry:?} is no registry address: HTTPS, or HTTP to this machine"));
        }
        json::parse_bytes(&bindings).map_err(|e| format!("the bindings are not JSON: {e}"))?;
        let identity = bindings_package(&bindings).ok_or("the bindings name no package")?;
        let (major, minor, patch) = ENGINE_VERSION;
        let bindings_hash = to_hex(&sha256(&bindings));
        Ok(Build {
            registry,
            identity,
            engine: format!("{major}.{minor}.{patch}"),
            bindings,
            bindings_hash,
            platform,
        })
    }

    pub fn identity(&self) -> &str {
        &self.identity
    }

    pub fn engine(&self) -> &str {
        &self.engine
    }

    pub fn bindings_hash(&self) -> &str {
        &self.bindings_hash
    }

    /// Which publication is released for this build: its metadata only
    /// (09 §7.4 items 1–2).
    pub fn lookup(&self) -> Request {
        let body = Json::Object(vec![
            ("identity".into(), Json::String(self.identity.clone())),
            ("engine".into(), Json::String(self.engine.clone())),
            ("bindingsHash".into(), Json::String(self.bindings_hash.clone())),
            ("platform".into(), Json::String(self.platform.name().into())),
            ("archive".into(), Json::Bool(false)),
        ]);
        Request {
            post: true,
            url: format!("{}v1/releases", self.registry),
            body: body.to_text().into_bytes(),
        }
    }

    /// The archive of `release`, from its immutable address.
    pub fn archive(&self, release: &Release) -> Request {
        Request {
            post: false,
            url: format!(
                "{}v1/packages/{}/archive?version={}",
                self.registry, release.identity, release.version
            ),
            body: Vec::new(),
        }
    }
}

/// What a shell keeps beside a release's archive: the release, and the
/// build it was fetched for, so that another build (new bindings, a new
/// engine) never runs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub identity: String,
    pub version: String,
    /// The engine the package requires: `MAJOR.MINOR`.
    pub engine: String,
    /// The archive's SHA-256 in lowercase hex, as the registry gave it.
    pub hash: String,
    /// The build's engine and bindings hash.
    pub build_engine: String,
    pub bindings_hash: String,
}

impl Release {
    /// The hash as the `load` message carries it.
    pub fn digest(&self) -> Option<Digest> {
        digest_of(&self.hash)
    }

    /// Whether this release was fetched for `build`.
    pub fn is_for(&self, build: &Build) -> bool {
        self.identity == build.identity
            && self.build_engine == build.engine
            && self.bindings_hash == build.bindings_hash
    }

    pub fn to_json(&self) -> String {
        Json::Object(vec![
            ("identity".into(), Json::String(self.identity.clone())),
            ("version".into(), Json::String(self.version.clone())),
            ("engine".into(), Json::String(self.engine.clone())),
            ("hash".into(), Json::String(self.hash.clone())),
            ("buildEngine".into(), Json::String(self.build_engine.clone())),
            ("bindingsHash".into(), Json::String(self.bindings_hash.clone())),
        ])
        .to_text()
    }

    pub fn from_json(bytes: &[u8]) -> Option<Release> {
        let value = json::parse_bytes(bytes).ok()?;
        let text = |key: &str| match value.get(key) {
            Some(Json::String(text)) => Some(text.clone()),
            _ => None,
        };
        let release = Release {
            identity: text("identity")?,
            version: text("version")?,
            engine: text("engine")?,
            hash: text("hash")?,
            build_engine: text("buildEngine")?,
            bindings_hash: text("bindingsHash")?,
        };
        release.digest().map(|_| release)
    }
}

/// `N` without a leading zero, or `0`.
fn number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) && (text == "0" || !text.starts_with('0'))
}

/// A package version: `MAJOR.MINOR.PATCH` (09 §8.1).
fn is_version(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() == 3 && parts.iter().all(|part| number(part))
}

/// A required engine: `MAJOR.MINOR` (09 §8.3).
fn is_requirement(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() == 2 && parts.iter().all(|part| number(part))
}

/// What the registry answered the lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lookup {
    Released(Release),
    /// Nothing is released for this build: it is not registered, or no
    /// publication passes its bindings and engine (404).
    Nothing,
}

/// The registry's answer to [`Build::lookup`]; an error is an answer the
/// shell cannot use, which changes nothing it has.
pub fn lookup_answer(build: &Build, status: u16, body: &[u8]) -> Result<Lookup, String> {
    if status == 404 {
        return Ok(Lookup::Nothing);
    }
    if status != 200 {
        return Err(format!("the registry answered {status}"));
    }
    let value = json::parse_bytes(body).map_err(|e| format!("the registry's answer is not JSON: {e}"))?;
    let text = |key: &str| match value.get(key) {
        Some(Json::String(text)) => Ok(text.clone()),
        _ => Err(format!("the registry's answer has no {key}")),
    };
    let release = Release {
        identity: text("identity")?,
        version: text("version")?,
        engine: text("engine")?,
        hash: text("hash")?,
        build_engine: build.engine.clone(),
        bindings_hash: build.bindings_hash.clone(),
    };
    if release.identity != build.identity {
        return Err(format!("the registry released {} for {}", release.identity, build.identity));
    }
    if release.digest().is_none() {
        return Err("the registry's hash is not a SHA-256".into());
    }
    if !is_version(&release.version) || !is_requirement(&release.engine) {
        return Err("the registry's version or engine is not one".into());
    }
    Ok(Lookup::Released(release))
}

/// Checks a fetched archive before it becomes the current one: the
/// release is this build's (its exact bindings and engine), the
/// registry's hash, the load steps up to the document (09 §7.3), the
/// package and version the lookup named, and the deploy check against the
/// build's bindings (09 §10.3). What the core checks when it loads the
/// archive at the next open comes on top.
pub fn check_archive(build: &Build, release: &Release, status: u16, archive: &[u8]) -> Result<(), String> {
    if !release.is_for(build) {
        return Err("the release was looked up for another build".into());
    }
    if status != 200 {
        return Err(format!("the registry answered {status} for the archive"));
    }
    let digest = release.digest().ok_or("the release has no SHA-256")?;
    if sha256(archive) != digest {
        return Err("the archive does not match the released hash".into());
    }
    let document = load_document(&Load { archive: archive.to_vec(), hash: Some(digest), bindings: None })
        .map_err(|e| format!("the archive does not load: {:?}", e.reason))?;
    let manifest = &document.package.manifest;
    let option = |name: &str| {
        manifest.options.iter().find(|(key, _)| key == name).and_then(|(_, member)| match &member.value {
            Value::Text(text) => Some(text.to_string()),
            _ => None,
        })
    };
    if format!("{}/{}", manifest.owner, manifest.name) != release.identity {
        return Err("the archive is another package".into());
    }
    if option("version").as_deref() != Some(release.version.as_str())
        || option("engine").as_deref() != Some(release.engine.as_str())
    {
        return Err("the archive is not the released version".into());
    }
    if deploy_check(&build.bindings, &document.package).iter().any(Diagnostic::is_error) {
        return Err("the archive does not pass the build's bindings".into());
    }
    Ok(())
}

/// Where a loaded archive came from (09 §7.3, §7.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Given to the app (a development run): the current archive.
    Given,
    /// The release fetched for this build at an earlier open: the current
    /// archive when there is one.
    Current,
    /// The last archive that loaded on this device.
    LastGood,
    /// The copy shipped with the app (the bundle's or the page's
    /// `app.dsnpkg`): the current archive when none is given or fetched,
    /// else the last fallback.
    Bundled,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Given => "the given archive",
            Source::Current => "the current release",
            Source::LastGood => "the last archive that loaded",
            Source::Bundled => "the bundled archive",
        }
    }
}

/// The package `bindings` are for: their `package`, a PKGREF (01 §5).
fn bindings_package(bindings: &[u8]) -> Option<String> {
    match json::parse_bytes(bindings).ok()?.get("package") {
        Some(Json::String(identity)) if is_pkgref(identity) => Some(identity.clone()),
        _ => None,
    }
}

/// The package an archive is: `owner/name` from its manifest, when it
/// reads.
pub fn package_of(archive: &[u8]) -> Option<String> {
    let archive = PackageArchive::read(archive).ok()?;
    match parse_file("package.dsn", archive.get("package.dsn")?).0? {
        File::Package { manifest, .. } => Some(format!("{}/{}", manifest.owner, manifest.name)),
        _ => None,
    }
}

/// The package the app is, when the shell can tell: the one its bindings
/// are for, else the one of the archive it is given or ships, read when
/// the shell reads it. Bindings that name no valid package tell nothing
/// (and still go with every load, 09 §7.3 item 6).
pub fn app_package(bindings: Option<&[u8]>, archive: Option<&[u8]>) -> Option<String> {
    bindings.and_then(bindings_package).or_else(|| archive.and_then(package_of))
}

/// Whether a kept archive (the current release, a last-good, the earlier
/// layout's) may run for the app: an address or a data folder can serve
/// one app and later another, so with the app known only an archive whose
/// own manifest names its package runs, whatever a record says; with the
/// app unknown (offline, no bindings, nothing given or shipped to read)
/// the folder's own archive runs.
pub fn runs_for(app: Option<&str>, archive: &[u8]) -> bool {
    app.is_none_or(|app| package_of(archive).as_deref() == Some(app))
}

/// The record of the last archive that loaded: its hash, the package it
/// is, and its release when it came from the registry. A shell keeps
/// archives by their hash and this record beside them: the archive first,
/// then the record in one replace, so the pair is always whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastGood {
    pub hash: String,
    /// `owner/name`; `None` when its manifest did not read.
    pub package: Option<String>,
    pub release: Option<Release>,
}

impl LastGood {
    /// The record of `archive`, the registry's `release` when it was one.
    pub fn of(archive: &[u8], release: Option<&Release>) -> LastGood {
        LastGood {
            hash: to_hex(&sha256(archive)),
            package: package_of(archive).or_else(|| release.map(|release| release.identity.clone())),
            release: release.cloned(),
        }
    }

    pub fn to_json(&self) -> String {
        let mut members = vec![("hash".into(), Json::String(self.hash.clone()))];
        if let Some(package) = &self.package {
            members.push(("package".into(), Json::String(package.clone())));
        }
        if let Some(release) = &self.release {
            members.push(("release".into(), json::parse(&release.to_json()).unwrap_or(Json::Null)));
        }
        Json::Object(members).to_text()
    }

    /// The record in `bytes`; `None` unless it is whole: a SHA-256, and a
    /// release with that same hash and package when it has one.
    pub fn from_json(bytes: &[u8]) -> Option<LastGood> {
        let value = json::parse_bytes(bytes).ok()?;
        let Some(Json::String(hash)) = value.get("hash") else { return None };
        let package = match value.get("package") {
            None => None,
            Some(Json::String(package)) => Some(package.clone()),
            Some(_) => return None,
        };
        let release = match value.get("release") {
            None => None,
            Some(release) => Some(Release::from_json(release.to_text().as_bytes())?),
        };
        let record = LastGood { hash: hash.clone(), package, release };
        let digest = record.digest()?;
        if record.release.as_ref().is_some_and(|r| {
            r.digest() != Some(digest) || record.package.as_ref().is_some_and(|p| *p != r.identity)
        }) {
            return None;
        }
        Some(record)
    }

    pub fn digest(&self) -> Option<Digest> {
        digest_of(&self.hash)
    }
}

/// A SHA-256 written as 64 lowercase hex digits.
fn digest_of(hex: &str) -> Option<Digest> {
    let bytes = hex.as_bytes();
    if bytes.len() != 64 || !bytes.iter().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b)) {
        return None;
    }
    let mut digest = [0u8; 32];
    for (i, pair) in bytes.chunks(2).enumerate() {
        digest[i] = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(digest)
}

/// What reading a record gave a shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stored {
    /// There is none.
    Missing,
    /// It is there and cannot be read.
    Unreadable,
    Bytes(Vec<u8>),
}

/// The archives a shell's records name: the last-good record's when it is
/// whole, and the current release's. A shell removes every other archive
/// it keeps, and the earlier layout's last-good once the last-good record
/// names an archive that is there.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Named {
    pub current: Option<String>,
    pub last_good: Option<String>,
}

impl Named {
    pub fn of(current: &Stored, last_good: &Stored) -> Named {
        let bytes = |stored: &Stored| match stored {
            Stored::Bytes(bytes) => Some(bytes.clone()),
            Stored::Missing | Stored::Unreadable => None,
        };
        Named {
            current: bytes(current).and_then(|bytes| Release::from_json(&bytes)).map(|release| release.hash),
            last_good: bytes(last_good)
                .and_then(|bytes| LastGood::from_json(&bytes))
                .map(|record| record.hash),
        }
    }

    /// Whether a record names the archive with this hash.
    pub fn names(&self, hash: &str) -> bool {
        [&self.current, &self.last_good].into_iter().flatten().any(|named| named == hash)
    }
}

/// Where a candidate's bytes are, for the shell to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Archive {
    /// The archive given to the app.
    Given,
    /// The copy shipped with the app, which must be there.
    Bundled,
    /// The archive the shell keeps under this hash; it may be missing.
    Kept(String),
    /// The last-good archive of the earlier layout, kept without a record;
    /// it may be missing.
    EarlierLastGood,
}

/// One archive to try: where from, its bytes, the hash it loads with, and
/// the release it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub source: Source,
    pub archive: Archive,
    pub hash: Option<Digest>,
    pub release: Option<Release>,
}

/// The archives a shell tries, in order (09 §7.3, §7.4): the current one —
/// the given archive, else the release fetched for this build, else the
/// shipped copy — then the last-good one, then the shipped copy when it
/// was not current. A fetched release is current, and a last-good from the
/// registry runs, only for the build it was fetched for, each with the
/// registry's hash. A last-good that is no release runs with the hash its
/// record keeps; a record that is there and not whole runs nothing; with
/// no record, the earlier layout's last-good is tried, which never was a
/// registry release. When the shell knows the app's package before it
/// reads anything (`app`, [`app_package`]) a last-good whose record names
/// another package is left out; the shell still loads a kept archive only
/// when [`runs_for`] the app it knows by then, from its bytes. The given
/// and the shipped copy load without a hash.
pub fn candidates(
    given: bool,
    shipped: bool,
    build: Option<&Build>,
    app: Option<&str>,
    current: &Stored,
    last_good: &Stored,
) -> Vec<Candidate> {
    let for_build = |release: &Release| build.is_some_and(|build| release.is_for(build));
    let for_app = |record: &LastGood| app.is_none_or(|app| record.package.as_deref() == Some(app));
    let mut candidates = Vec::with_capacity(3);
    let mut bundled = shipped.then_some(Candidate {
        source: Source::Bundled,
        archive: Archive::Bundled,
        hash: None,
        release: None,
    });
    let current = match current {
        Stored::Bytes(bytes) => Release::from_json(bytes).filter(&for_build),
        Stored::Missing | Stored::Unreadable => None,
    };
    if given {
        candidates.push(Candidate {
            source: Source::Given,
            archive: Archive::Given,
            hash: None,
            release: None,
        });
    } else if let Some(release) = current {
        let archive = Archive::Kept(release.hash.clone());
        candidates.push(Candidate {
            source: Source::Current,
            archive,
            hash: release.digest(),
            release: Some(release),
        });
    } else {
        candidates.extend(bundled.take());
    }
    match last_good {
        Stored::Missing => candidates.push(Candidate {
            source: Source::LastGood,
            archive: Archive::EarlierLastGood,
            hash: None,
            release: None,
        }),
        Stored::Bytes(bytes) => {
            if let Some(record) =
                LastGood::from_json(bytes).filter(|r| r.release.as_ref().is_none_or(for_build) && for_app(r))
            {
                let archive = Archive::Kept(record.hash.clone());
                candidates.push(Candidate {
                    source: Source::LastGood,
                    archive,
                    hash: record.digest(),
                    release: record.release,
                });
            }
        }
        Stored::Unreadable => {}
    }
    candidates.extend(bundled);
    candidates
}

#[cfg(test)]
mod tests {
    use desen_core::base::archive::{Archive, Entry};

    use super::*;

    const BINDINGS: &str = r#"{"desen":1,"package":"acme/notes","api":"https://api.example","actions":{}}"#;

    fn build() -> Build {
        Build::new("https://registry.example/desen", BINDINGS.as_bytes().to_vec(), Platform::Web).unwrap()
    }

    fn archive(identity: &str, version: &str) -> Vec<u8> {
        let manifest = format!(
            "desen 1\n\npackage {identity}\n  version: \"{version}\"\n  engine: \"1.0\"\n  entry: home\n"
        );
        let home = "page home\n\nthing home\n  geometry.size: 100\n  structure.screen: true\n";
        Archive::from_entries(vec![
            Entry { path: "package.dsn".into(), bytes: manifest.into_bytes() },
            Entry { path: "pages/home.dsn".into(), bytes: home.as_bytes().to_vec() },
        ])
        .unwrap()
        .to_bytes()
    }

    fn released(bytes: &[u8], version: &str) -> Release {
        let answer = format!(
            r#"{{"identity":"acme/notes","version":"{version}","engine":"1.0","hash":"{}"}}"#,
            to_hex(&sha256(bytes))
        );
        match lookup_answer(&build(), 200, answer.as_bytes()).unwrap() {
            Lookup::Released(release) => release,
            Lookup::Nothing => panic!("nothing released"),
        }
    }

    #[test]
    fn a_build_asks_with_its_identity_engine_and_exact_bindings_hash() {
        let build = build();
        assert_eq!(build.identity(), "acme/notes");
        assert_eq!(build.bindings_hash(), to_hex(&sha256(BINDINGS.as_bytes())));
        let lookup = build.lookup();
        assert!(lookup.post);
        assert_eq!(lookup.url, "https://registry.example/desen/v1/releases");
        let body = json::parse_bytes(&lookup.body).unwrap();
        assert_eq!(body.get("archive"), Some(&Json::Bool(false)), "metadata only");
        assert_eq!(body.get("engine"), Some(&Json::String(build.engine().into())));
        let release = released(&archive("acme/notes", "1.2.0"), "1.2.0");
        assert_eq!(
            build.archive(&release).url,
            "https://registry.example/desen/v1/packages/acme/notes/archive?version=1.2.0"
        );
        for bad in ["http://registry.example/", "ftp://x/", "https://a.example/?x", "https://u@a.example/"] {
            assert!(Build::new(bad, BINDINGS.as_bytes().to_vec(), Platform::Web).is_err(), "{bad}");
        }
        assert!(
            Build::new("http://127.0.0.1:8000", BINDINGS.as_bytes().to_vec(), Platform::Web).is_ok(),
            "loopback in development"
        );
        assert!(
            Build::new("https://r.example/", b"{\"desen\":1}".to_vec(), Platform::Web).is_err(),
            "bindings name the package"
        );
    }

    #[test]
    fn a_checked_archive_is_the_released_one() {
        let bytes = archive("acme/notes", "1.2.0");
        let release = released(&bytes, "1.2.0");
        assert_eq!(check_archive(&build(), &release, 200, &bytes), Ok(()));
        let mut tampered = bytes.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 1;
        assert!(check_archive(&build(), &release, 200, &tampered).is_err(), "not the released hash");
        assert!(check_archive(&build(), &release, 500, &bytes).is_err(), "no archive");
        let other = archive("acme/other", "1.2.0");
        assert!(check_archive(&build(), &released(&other, "1.2.0"), 200, &other).is_err(), "another package");
        let older = archive("acme/notes", "1.1.0");
        assert!(check_archive(&build(), &released(&older, "1.2.0"), 200, &older).is_err(), "another version");
    }

    #[test]
    fn an_archive_is_checked_for_the_build_it_was_looked_up_for() {
        let bytes = archive("acme/notes", "1.2.0");
        let release = released(&bytes, "1.2.0");
        // Bindings that differ only in their whitespace are another build.
        let spaced =
            Build::new("https://registry.example/desen", format!("{BINDINGS}\n").into_bytes(), Platform::Web)
                .unwrap();
        assert_ne!(spaced.bindings_hash(), build().bindings_hash());
        assert!(check_archive(&spaced, &release, 200, &bytes).is_err(), "another bindings hash");
        let other_engine = Release { build_engine: "9.9.9".into(), ..release.clone() };
        assert!(check_archive(&build(), &other_engine, 200, &bytes).is_err(), "another engine");
        let other_hash = Release { bindings_hash: "0".repeat(64), ..release.clone() };
        assert!(
            check_archive(&build(), &other_hash, 200, &bytes).is_err(),
            "a release kept for another build"
        );
        assert_eq!(check_archive(&build(), &release, 200, &bytes), Ok(()));
    }

    #[test]
    fn the_registry_answer_is_checked() {
        assert_eq!(lookup_answer(&build(), 404, b"{}"), Ok(Lookup::Nothing));
        assert!(lookup_answer(&build(), 500, b"{}").is_err());
        assert!(lookup_answer(&build(), 200, b"not json").is_err());
        let foreign = format!(
            r#"{{"identity":"acme/other","version":"1.0.0","engine":"1.0","hash":"{}"}}"#,
            "0".repeat(64)
        );
        assert!(lookup_answer(&build(), 200, foreign.as_bytes()).is_err(), "another package");
        let short = r#"{"identity":"acme/notes","version":"1.0.0","engine":"1.0","hash":"abc"}"#;
        assert!(lookup_answer(&build(), 200, short.as_bytes()).is_err());
        let hash = "0".repeat(64);
        for (version, engine) in [
            ("1.0.0#x", "1.0"),
            ("1.0.0&archive=1", "1.0"),
            ("01.0.0", "1.0"),
            ("1.0", "1.0"),
            ("1.0.0.0", "1.0"),
            ("1.0.0", "1"),
            ("1.0.0", "1.0.0"),
            ("1.0.0", "1.x"),
        ] {
            let answer = format!(
                r#"{{"identity":"acme/notes","version":"{version}","engine":"{engine}","hash":"{hash}"}}"#
            );
            assert!(lookup_answer(&build(), 200, answer.as_bytes()).is_err(), "{version} {engine}");
        }
        let good =
            format!(r#"{{"identity":"acme/notes","version":"10.0.3","engine":"1.0","hash":"{hash}"}}"#);
        assert!(matches!(lookup_answer(&build(), 200, good.as_bytes()), Ok(Lookup::Released(_))));
    }

    #[test]
    fn an_archive_this_build_cannot_run_is_refused() {
        // The package calls an action the build's bindings do not bind.
        let manifest =
            "desen 1\n\npackage acme/notes\n  version: \"1.3.0\"\n  engine: \"1.0\"\n  entry: home\n";
        let home = "page home\n\nthing home\n  geometry.size: 100\n  interaction.pointer.click: invoke submit(order: \"x\")\n  structure.screen: true\n";
        let unbound = Archive::from_entries(vec![
            Entry { path: "contract.dsn".into(), bytes: b"action submit(order: text): none\n".to_vec() },
            Entry { path: "package.dsn".into(), bytes: manifest.as_bytes().to_vec() },
            Entry { path: "pages/home.dsn".into(), bytes: home.as_bytes().to_vec() },
        ])
        .unwrap()
        .to_bytes();
        let release = released(&unbound, "1.3.0");
        let refused = check_archive(&build(), &release, 200, &unbound);
        assert!(refused.as_ref().is_err_and(|e| e.contains("bindings")), "{refused:?}");
        // The package needs a newer engine than this one.
        let manifest =
            "desen 1\n\npackage acme/notes\n  version: \"1.4.0\"\n  engine: \"1.9\"\n  entry: home\n";
        let ahead = Archive::from_entries(vec![
            Entry { path: "package.dsn".into(), bytes: manifest.as_bytes().to_vec() },
            Entry {
                path: "pages/home.dsn".into(),
                bytes: b"page home\n\nthing home\n  geometry.size: 100\n  structure.screen: true\n".to_vec(),
            },
        ])
        .unwrap()
        .to_bytes();
        let answer = format!(
            r#"{{"identity":"acme/notes","version":"1.4.0","engine":"1.9","hash":"{}"}}"#,
            to_hex(&sha256(&ahead))
        );
        let Ok(Lookup::Released(release)) = lookup_answer(&build(), 200, answer.as_bytes()) else {
            panic!("the lookup itself is well formed")
        };
        let refused = check_archive(&build(), &release, 200, &ahead);
        assert!(refused.as_ref().is_err_and(|e| e.contains("Engine")), "{refused:?}");
    }

    #[test]
    fn a_kept_release_belongs_to_its_build() {
        let release = released(&archive("acme/notes", "1.2.0"), "1.2.0");
        let kept = Release::from_json(release.to_json().as_bytes()).unwrap();
        assert_eq!(kept, release);
        assert!(kept.is_for(&build()));
        let rebound = Build::new(
            "https://registry.example/desen/",
            BINDINGS.replace("api.example", "api2.example").into_bytes(),
            Platform::Web,
        )
        .unwrap();
        assert!(!kept.is_for(&rebound), "new bindings are another build");
        assert_eq!(Release::from_json(b"{}"), None);
        assert_eq!(kept.digest().map(|d| to_hex(&d)), Some(kept.hash.clone()));
    }

    #[test]
    fn a_last_good_runs_only_for_its_own_app_and_for_its_folder_when_nothing_tells() {
        let (a, b) = (archive("acme/a", "1.0.0"), archive("acme/b", "1.0.0"));
        assert_eq!((package_of(&a).as_deref(), package_of(&b).as_deref()), (Some("acme/a"), Some("acme/b")));
        assert_eq!(package_of(b"not an archive"), None);
        let record = LastGood::of(&a, None);
        assert_eq!(record.package.as_deref(), Some("acme/a"));
        assert_eq!(LastGood::from_json(record.to_json().as_bytes()), Some(record.clone()));
        let last_good = Stored::Bytes(record.to_json().into_bytes());
        let sources = |app: Option<&str>, shipped: bool| -> Vec<Source> {
            candidates(false, shipped, None, app, &Stored::Missing, &last_good)
                .into_iter()
                .map(|c| c.source)
                .collect()
        };
        assert_eq!(sources(Some("acme/b"), true), [Source::Bundled], "B never runs A's archive");
        assert_eq!(sources(Some("acme/a"), true), [Source::Bundled, Source::LastGood]);
        assert_eq!(sources(None, false), [Source::LastGood], "offline, the folder's app still opens");
        // A record that does not say its package runs only when nothing tells the app.
        let unnamed = Stored::Bytes(LastGood { package: None, ..record.clone() }.to_json().into_bytes());
        assert!(candidates(false, true, None, Some("acme/a"), &Stored::Missing, &unnamed).len() == 1);
        assert_eq!(candidates(false, false, None, None, &Stored::Missing, &unnamed).len(), 1);
        // The app is what its bindings name, else what it ships or is given.
        let bindings = br#"{"desen":1,"package":"acme/b"}"#;
        assert_eq!(app_package(Some(bindings), Some(&a)).as_deref(), Some("acme/b"));
        assert_eq!(app_package(Some(b"{}"), Some(&a)).as_deref(), Some("acme/a"));
        assert_eq!(app_package(None, None), None);
        // A kept archive runs for the app its own manifest names, whatever a record says.
        assert!(runs_for(Some("acme/a"), &a) && !runs_for(Some("acme/b"), &a) && runs_for(None, &a));
        assert!(!runs_for(Some("acme/a"), b"not an archive") && runs_for(None, b"not an archive"));
        let lying = Stored::Bytes(
            LastGood { package: Some("acme/b".into()), ..record.clone() }.to_json().into_bytes(),
        );
        let planned = candidates(false, false, None, Some("acme/b"), &Stored::Missing, &lying);
        assert_eq!(
            planned[0].archive,
            super::Archive::Kept(record.hash.clone()),
            "the label passes the plan"
        );
        assert!(!runs_for(Some("acme/b"), &a), "and the bytes do not");
        // Bindings name the app only with a PKGREF; else the archive does.
        for package in ["/", "acme/", "/notes", "Acme/notes", "a--b/notes", "acme/notes/x", "acme notes"] {
            let bindings = format!(r#"{{"desen":1,"package":"{package}"}}"#);
            assert_eq!(
                app_package(Some(bindings.as_bytes()), Some(&a)).as_deref(),
                Some("acme/a"),
                "{package}"
            );
        }
        // A release record of another package than it names is not whole.
        let release = released(&archive("acme/notes", "1.2.0"), "1.2.0");
        let kept = LastGood::of(&archive("acme/notes", "1.2.0"), Some(&release));
        assert_eq!(kept.package.as_deref(), Some("acme/notes"));
        let lying = LastGood { package: Some("acme/other".into()), ..kept };
        assert_eq!(LastGood::from_json(lying.to_json().as_bytes()), None);
    }
}
