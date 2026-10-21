//! A Desen app package for an installed runner (`<Name>.desen`): the
//! design's archive, the developer's bindings and the package's own
//! release configuration, in one folder. A runner that opens one runs it
//! as that app: its bundled copy, bindings, registry and data folder are
//! the package's, never the runner's own bundle's.
//!
//! ```text
//! <Name>.desen/app.dsnpkg      the archive, the package's bundled copy (09 §7.3)
//! <Name>.desen/bindings.json   the developer's bindings, when the build has them
//! <Name>.desen/desen.json      {"desen": 1, "package": "<owner/name>", "registry": "<url>"}
//! ```
//!
//! `desen.json` is the package's deployment data: `package` is the app it
//! is (its producer writes the archive's own identity), which names its
//! data folder and which every kept archive must be; `registry`, when
//! given, is where it asks for its release (09 §7.4). Opening reads only
//! these: the archive is read when its turn comes, so a missing or broken
//! one still lets the last archive that loaded run. Bindings that name
//! another valid package contradict the package, and it does not open;
//! bindings that name no valid package still go with every load.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use desen_core::base::json::{self, Json};
use desen_core::engine::package::valid_identity;

use crate::Problem;
use crate::storage::DataDir;

pub const ARCHIVE: &str = "app.dsnpkg";
pub const BINDINGS: &str = "bindings.json";
pub const CONFIG: &str = "desen.json";

/// The most a package's configuration or bindings may hold.
const SMALL_FILE: u64 = 1024 * 1024;

/// An app package as a runner opens it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPackage {
    /// The archive, read when its turn comes like a bundle's.
    pub archive: PathBuf,
    pub bindings: Option<Vec<u8>>,
    pub registry: Option<String>,
    /// The app it is, `owner/name`: its data folder's name.
    pub identity: String,
}

/// The text of `desen.json` for the app `identity` that asks `registry`.
pub fn config(identity: &str, registry: Option<&str>) -> String {
    let mut members =
        vec![("desen".into(), Json::Number(1.0)), ("package".into(), Json::String(identity.into()))];
    if let Some(registry) = registry {
        members.push(("registry".into(), Json::String(registry.into())));
    }
    Json::Object(members).to_text()
}

fn read_small(path: &Path) -> Result<Option<Vec<u8>>, Problem> {
    match std::fs::metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Problem(format!("cannot read {}: {e}", path.display()))),
        Ok(meta) if !meta.is_file() || meta.len() > SMALL_FILE => {
            return Err(Problem(format!("{} is not a file of at most 1 MiB", path.display())));
        }
        Ok(_) => {}
    }
    std::fs::read(path).map(Some).map_err(|e| Problem(format!("cannot read {}: {e}", path.display())))
}

impl AppPackage {
    /// Opens the package at `dir` from its deployment data: `desen.json`
    /// must be whole and name a PKGREF, a registry needs the bindings its
    /// release is looked up for, and bindings must not name another
    /// package. The archive is not read here.
    pub fn open(dir: &Path) -> Result<AppPackage, Problem> {
        let name = dir.display();
        let config = read_small(&dir.join(CONFIG))?
            .ok_or_else(|| Problem(format!("{name} is no app package: it has no {CONFIG}")))?;
        let value = json::parse_bytes(&config).map_err(|e| Problem(format!("{name}/{CONFIG}: {e}")))?;
        let Json::Object(members) = &value else {
            return Err(Problem(format!("{name}/{CONFIG} is not an object")));
        };
        let repeated =
            members.iter().enumerate().any(|(at, (key, _))| members[..at].iter().any(|(k, _)| k == key));
        if repeated
            || value.get("desen") != Some(&Json::Number(1.0))
            || members.iter().any(|(key, _)| !matches!(key.as_str(), "desen" | "package" | "registry"))
        {
            return Err(Problem(format!(
                "{name}/{CONFIG} holds `desen: 1`, the `package` and an optional `registry` only"
            )));
        }
        let identity = match value.get("package") {
            Some(Json::String(identity)) if valid_identity(identity) => identity.clone(),
            _ => return Err(Problem(format!("{name}/{CONFIG} names no package (owner/name)"))),
        };
        let registry = match value.get("registry") {
            None => None,
            Some(Json::String(registry)) => Some(registry.clone()),
            Some(_) => return Err(Problem(format!("{name}/{CONFIG}: the registry is an address"))),
        };
        let bindings = read_small(&dir.join(BINDINGS))?;
        if registry.is_some() && bindings.is_none() {
            return Err(Problem(format!("{name} names a registry but has no {BINDINGS}")));
        }
        let named =
            bindings.as_deref().and_then(|bindings| desen_shell::update::app_package(Some(bindings), None));
        if named.as_ref().is_some_and(|named| *named != identity) {
            return Err(Problem(format!(
                "{name} is {identity} but its bindings are for {}; it does not open",
                named.unwrap_or_default()
            )));
        }
        Ok(AppPackage { archive: dir.join(ARCHIVE), bindings, registry, identity })
    }

    /// Its data folder: `~/Library/Application Support/desen-packages/<owner>/<name>`,
    /// its own whichever runner opens it.
    pub fn data(&self, home: &Path) -> DataDir {
        let (owner, name) = self.identity.split_once('/').unwrap_or((&self.identity, ""));
        DataDir::new(
            home.join("Library").join("Application Support").join("desen-packages").join(owner).join(name),
        )
    }
}

#[cfg(test)]
mod tests {
    use desen_core::base::archive::{Archive, Entry};

    use super::*;
    use crate::storage::tests::TempDir;

    fn archive(identity: &str) -> Vec<u8> {
        let manifest = format!(
            "desen 1\n\npackage {identity}\n  version: \"1.0.0\"\n  engine: \"1.0\"\n  entry: home\n"
        );
        Archive::from_entries(vec![
            Entry { path: "package.dsn".into(), bytes: manifest.into_bytes() },
            Entry {
                path: "pages/home.dsn".into(),
                bytes: b"page home\n\nthing home\n  geometry.size: 100\n  structure.screen: true\n".to_vec(),
            },
        ])
        .unwrap()
        .to_bytes()
    }

    fn package(name: &str, files: &[(&str, &[u8])]) -> (TempDir, PathBuf) {
        let temp = TempDir::new(name);
        let dir = temp.0.join("Notes.desen");
        std::fs::create_dir_all(&dir).unwrap();
        for (file, bytes) in files {
            std::fs::write(dir.join(file), bytes).unwrap();
        }
        (temp, dir)
    }

    #[test]
    fn a_package_is_its_own_app_with_its_own_data_folder() {
        let bindings = br#"{"desen":1,"package":"acme/notes"}"#;
        let config = config("acme/notes", Some("https://registry.example/"));
        let (_temp, dir) = package(
            "app-package",
            &[(ARCHIVE, &archive("acme/notes")), (BINDINGS, bindings), (CONFIG, config.as_bytes())],
        );
        let opened = AppPackage::open(&dir).unwrap();
        assert_eq!(opened.identity, "acme/notes");
        assert_eq!(opened.registry.as_deref(), Some("https://registry.example/"));
        assert_eq!(opened.bindings.as_deref(), Some(&bindings[..]));
        assert_eq!(opened.archive, dir.join(ARCHIVE));
        assert_eq!(
            opened.data(Path::new("/Users/a")).root(),
            Path::new("/Users/a/Library/Application Support/desen-packages/acme/notes")
        );
        // Without a registry the package runs as it is.
        let (_temp, plain) = package(
            "app-package-plain",
            &[(ARCHIVE, &archive("acme/notes")), (CONFIG, br#"{"desen":1,"package":"acme/notes"}"#)],
        );
        assert_eq!(AppPackage::open(&plain).unwrap().registry, None);
        // Its deployment data tells the app: a missing or broken archive still opens.
        let (_temp, broken) =
            package("app-package-no-archive", &[(CONFIG, br#"{"desen":1,"package":"acme/notes"}"#)]);
        assert_eq!(AppPackage::open(&broken).unwrap().identity, "acme/notes");
        // Bindings that name no valid package do not stop it; they go with the load.
        let (_temp, invalid) = package(
            "app-package-invalid-bindings",
            &[
                (CONFIG, br#"{"desen":1,"package":"acme/notes"}"#),
                (BINDINGS, br#"{"desen":1,"package":"acme/"}"#),
            ],
        );
        assert_eq!(
            AppPackage::open(&invalid).unwrap().bindings.as_deref(),
            Some(&br#"{"desen":1,"package":"acme/"}"#[..])
        );
    }

    #[test]
    fn a_package_that_is_not_whole_does_not_open() {
        let a = archive("acme/notes");
        type Files<'a> = Vec<(&'a str, &'a [u8])>;
        let cases: [(&str, Files<'_>); 9] = [
            (
                "a repeated version",
                vec![(ARCHIVE, &a), (CONFIG, br#"{"desen":1,"desen":2,"package":"acme/notes"}"#)],
            ),
            (
                "a repeated package",
                vec![
                    (ARCHIVE, &a),
                    (CONFIG, br#"{"desen":1,"package":"acme/notes","package":"acme/other"}"#),
                ],
            ),
            ("no config", vec![(ARCHIVE, &a)]),
            (
                "other members",
                vec![(ARCHIVE, &a), (CONFIG, br#"{"desen":1,"package":"acme/notes","id":"x"}"#)],
            ),
            ("wrong version", vec![(ARCHIVE, &a), (CONFIG, br#"{"desen":2,"package":"acme/notes"}"#)]),
            ("no package", vec![(ARCHIVE, &a), (CONFIG, br#"{"desen":1}"#)]),
            ("no PKGREF", vec![(ARCHIVE, &a), (CONFIG, br#"{"desen":1,"package":"acme/"}"#)]),
            (
                "registry without bindings",
                vec![
                    (ARCHIVE, &a),
                    (CONFIG, br#"{"desen":1,"package":"acme/notes","registry":"https://r.example/"}"#),
                ],
            ),
            (
                "bindings for another package",
                vec![
                    (ARCHIVE, &a),
                    (CONFIG, br#"{"desen":1,"package":"acme/notes","registry":"https://r.example/"}"#),
                    (BINDINGS, br#"{"desen":1,"package":"acme/other"}"#),
                ],
            ),
        ];
        for (label, files) in cases {
            let (_temp, dir) = package("app-package-broken", &files);
            assert!(AppPackage::open(&dir).is_err(), "{label}");
        }
    }
}
