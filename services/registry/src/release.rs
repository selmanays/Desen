//! Immutable app-build registrations and compatible release selection.

use std::fs;
use std::sync::{Arc, Mutex};

use desen_core::base::json::{self, Json};
use desen_core::engine::load::satisfies;
use desen_store::{Files, Store};

use super::{
    Error, MAX_PUBLICATION_BYTES, Publication, Registry, archive_files, hash, option, parse, parse_version,
    timestamp,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registration {
    pub identity: String,
    pub engine: String,
    pub bindings_hash: String,
}

impl Registration {
    pub fn metadata(&self) -> Json {
        Json::Object(vec![
            ("identity".into(), Json::String(self.identity.clone())),
            ("engine".into(), Json::String(self.engine.clone())),
            ("bindingsHash".into(), Json::String(self.bindings_hash.clone())),
        ])
    }

    fn key(&self) -> String {
        hash(format!("{}\0{}\0{}", self.identity, self.engine, self.bindings_hash).as_bytes())
    }
}

impl Registry {
    /// Bindings belong to an app build, outside the published source archive.
    /// Their exact UTF-8 bytes identify the build's release capability.
    pub fn register(&self, identity: &str, engine: &str, bindings: &[u8]) -> Result<Registration, Error> {
        super::validate_identity(identity)?;
        parse_version(engine)?;
        if bindings.len() > MAX_PUBLICATION_BYTES {
            return Err(Error::Invalid("registered bindings exceed the 16 MiB request budget".into()));
        }
        let value = json::parse_bytes(bindings).map_err(|error| Error::Invalid(error.to_string()))?;
        if !unique_members(&value) || !matches!(value, Json::Object(_)) {
            return Err(Error::Invalid("registered bindings need one JSON object with unique keys".into()));
        }
        if value.get("package") != Some(&Json::String(identity.into())) {
            return Err(Error::Invalid("registered bindings package does not match its identity".into()));
        }
        self.get(identity, None)?;
        let registration =
            Registration { identity: identity.into(), engine: engine.into(), bindings_hash: hash(bindings) };
        let lock = {
            let mut locks =
                self.locks.lock().map_err(|_| Error::Invalid("registration lock was interrupted".into()))?;
            locks
                .entry(format!("build:{}", registration.key()))
                .or_insert_with(|| Arc::new(Mutex::new(())))
                .clone()
        };
        let _lock = lock.lock().map_err(|_| Error::Invalid("registration lock was interrupted".into()))?;
        let directory = self.root.join("builds");
        fs::create_dir_all(&directory)?;
        let location = directory.join(registration.key());
        let snapshot = Files::from([("bindings.json".into(), bindings.to_vec())]);
        if !location.exists() {
            fs::create_dir(&location)?;
        }
        if location.join("history/index.json").exists() {
            if Store::open(&location)?.read(None)? != snapshot {
                return Err(Error::Corrupt("registered bindings do not match their hash".into()));
            }
        } else {
            Store::create_named(&location, "build", &snapshot, "registered", timestamp()?)?;
        }
        Ok(registration)
    }

    /// Returns the latest version deployable by this previously registered
    /// build. A newer incompatible publication does not replace its release,
    /// nor one that does not reach the build's `platform` (a release lookup
    /// without a platform, as `desen pull` makes, takes every publication).
    pub fn released(
        &self,
        identity: &str,
        engine: &str,
        bindings_hash: &str,
        platform: Option<&str>,
    ) -> Result<Publication, Error> {
        if platform.is_some_and(|platform| !super::PLATFORMS.contains(&platform)) {
            return Err(Error::Invalid(format!("platform must be one of {}", super::PLATFORMS.join(", "))));
        }
        super::validate_identity(identity)?;
        let engine_version = parse_version(engine)?;
        let engine_version = (
            u32::try_from(engine_version.0)
                .map_err(|_| Error::Invalid("engine version is out of range".into()))?,
            u32::try_from(engine_version.1)
                .map_err(|_| Error::Invalid("engine version is out of range".into()))?,
            u32::try_from(engine_version.2)
                .map_err(|_| Error::Invalid("engine version is out of range".into()))?,
        );
        if bindings_hash.len() != 64
            || !bindings_hash.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(Error::Invalid("bindings hash must be lowercase SHA-256".into()));
        }
        let registration = Registration {
            identity: identity.into(),
            engine: engine.into(),
            bindings_hash: bindings_hash.into(),
        };
        let location = self.root.join("builds").join(registration.key());
        if !location.exists() {
            return Err(Error::Missing(
                "register this app build's exact bindings before pulling a release".into(),
            ));
        }
        let files = Store::open(location)?.read(None)?;
        let bindings = files
            .get("bindings.json")
            .ok_or_else(|| Error::Corrupt("registered bindings are missing".into()))?;
        if hash(bindings) != bindings_hash {
            return Err(Error::Corrupt("registered bindings failed their hash check".into()));
        }
        let store = Store::open(self.location(identity)?)?;
        for revision in store.history()? {
            let publication = Publication::from_files(&store.read(Some(&revision.id))?)?;
            if publication.identity != identity {
                return Err(Error::Corrupt("registered release identity does not match its archive".into()));
            }
            let package = parse(&archive_files(&publication.archive)?)?;
            if option(&package, "entry").is_none()
                || platform.is_some_and(|platform| !publication.reaches(platform))
            {
                continue;
            }
            let required = publication
                .engine
                .split('.')
                .map(str::parse::<u32>)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| Error::Corrupt("published engine requirement is invalid".into()))?;
            if required.len() != 2 {
                return Err(Error::Corrupt("published engine requirement is invalid".into()));
            }
            if satisfies(engine_version, (required[0], required[1]))
                && !desen_core::binding::deploy_check(bindings, &package)
                    .iter()
                    .any(|diagnostic| diagnostic.is_error())
            {
                return Ok(publication);
            }
        }
        Err(Error::Missing("no publication is released for this app build's bindings and engine".into()))
    }
}

pub(crate) fn unique_members(value: &Json) -> bool {
    match value {
        Json::Object(members) => members.iter().enumerate().all(|(at, (name, value))| {
            !members[..at].iter().any(|(previous, _)| previous == name) && unique_members(value)
        }),
        Json::Array(items) => items.iter().all(unique_members),
        _ => true,
    }
}
