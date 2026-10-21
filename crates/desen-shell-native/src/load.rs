//! Which archive the window runs (09 §7.3, §7.4). The current archive is
//! the one given to the app; else the release the registry released for
//! this build, fetched at an earlier open ([`crate::update`]); else the
//! copy bundled with the app: the bundled copy is current on a first
//! launch and whenever the service has not answered. When the current
//! archive does not load, the shell tries the last archive that loaded on
//! this device, then the bundled copy unless it was the current one; with
//! none of them loadable, an empty window. A fallback is read from disk
//! only when its turn comes. A successful load becomes the last-good
//! archive. An archive from the registry loads with the registry's hash;
//! last-good loads with the hash its record keeps, and a last-good that
//! came from the registry only for the build it was fetched for. Only the
//! bundled copy and a given one load without a hash (09 §12.8).

#![forbid(unsafe_code)]

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use desen_core::base::sha256::Digest;
use desen_frame::{Load, LoadResult, Message, MessageBody};
use desen_shell::host::{Host, HostOutput};
use desen_shell::update::{self, Build, LastGood, Named, Release, Stored};

use crate::Problem;
use crate::storage::{DataDir, write_atomically};

pub use desen_shell::update::Source;

/// The archives an app can start from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Archives {
    pub given: Option<Vec<u8>>,
    /// The path of the bundle's `app.dsnpkg`, when the app has one.
    pub bundled: Option<PathBuf>,
    /// The build the registry releases for, when the app asks one: its
    /// fetched release is current.
    pub build: Option<Build>,
    /// The app's package when its deployment data names it (an opened app
    /// package's `desen.json`): known before any archive is read.
    pub app: Option<String>,
}

/// What loaded: where from, its hash, and the registry's release when it
/// was one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    pub source: Source,
    pub hash: Digest,
    pub release: Option<Release>,
}

/// Where a candidate's bytes are.
enum Bytes {
    /// Already in memory.
    Here(Vec<u8>),
    /// A file that must be there.
    File(PathBuf),
    /// A file that may be missing: then the candidate is skipped.
    Optional(PathBuf),
}

impl Bytes {
    /// The bytes, `None` for a missing optional file.
    fn read(self) -> Option<Result<Vec<u8>, Problem>> {
        let (path, optional) = match self {
            Bytes::Here(bytes) => return Some(Ok(bytes)),
            Bytes::File(path) => (path, false),
            Bytes::Optional(path) => (path, true),
        };
        match std::fs::read(&path) {
            Ok(bytes) => Some(Ok(bytes)),
            Err(e) if optional && e.kind() == ErrorKind::NotFound => None,
            Err(e) => Some(Err(cannot_read(&path, &e))),
        }
    }
}

/// What reading a record gave.
fn stored(path: &Path) -> Stored {
    match std::fs::read(path) {
        Ok(bytes) => Stored::Bytes(bytes),
        Err(e) if e.kind() == ErrorKind::NotFound => Stored::Missing,
        Err(_) => Stored::Unreadable,
    }
}

/// One archive to try: where from, its bytes, the hash it loads with, the
/// release it is, and whether it is the earlier layout's last-good.
type Try = (Source, Bytes, Option<Digest>, Option<Release>, bool);

/// The shared plan of [`desen_shell::update::candidates`] with this
/// folder's files, for the app as far as `app` tells before anything is
/// read.
fn candidates(archives: Archives, data: &DataDir, app: Option<&str>) -> Vec<Try> {
    let plan = update::candidates(
        archives.given.is_some(),
        archives.bundled.is_some(),
        archives.build.as_ref(),
        app,
        &stored(&data.current_release()),
        &stored(&data.last_good_record()),
    );
    let mut given = archives.given;
    plan.into_iter()
        .filter_map(|candidate| {
            let (bytes, earlier) = match candidate.archive {
                update::Archive::Given => (Bytes::Here(given.take()?), false),
                update::Archive::Bundled => (Bytes::File(archives.bundled.clone()?), false),
                update::Archive::Kept(hash) => (Bytes::Optional(data.archive(&hash)), false),
                update::Archive::EarlierLastGood => (Bytes::Optional(data.legacy_last_good()), true),
            };
            Some((candidate.source, bytes, candidate.hash, candidate.release, earlier))
        })
        .collect()
}

/// Sends `load` for each candidate in turn until one loads; returns where
/// it came from, or `None` for an empty window. The core accepts a new
/// `load` after a failed one (09 §4.2 item 1).
pub fn load(
    host: &mut Host,
    t: f64,
    archives: Archives,
    data: &DataDir,
    problems: &mut Vec<Problem>,
) -> Option<Source> {
    load_with_bindings(host, t, archives, data, problems, None)
}

/// Every fallback is executed with the same explicit developer bindings.
/// Failing to read a supplied bindings file happens before the load policy.
pub fn load_with_bindings(
    host: &mut Host,
    t: f64,
    archives: Archives,
    data: &DataDir,
    problems: &mut Vec<Problem>,
    bindings: Option<Vec<u8>>,
) -> Option<Source> {
    load_release(host, t, archives, data, problems, bindings).map(|loaded| loaded.source)
}

/// [`load_with_bindings`], with what loaded.
pub fn load_release(
    host: &mut Host,
    t: f64,
    archives: Archives,
    data: &DataDir,
    problems: &mut Vec<Problem>,
    bindings: Option<Vec<u8>>,
) -> Option<Loaded> {
    // The app is the one its bindings name, else the given archive's, else
    // the bundled copy's once its turn comes (read then, loadable or not).
    // An app package's deployment data names its app before anything is
    // read; then its bundled copy must be that package too.
    let declared = archives.app.is_some();
    let mut app =
        archives.app.clone().or_else(|| update::app_package(bindings.as_deref(), archives.given.as_deref()));
    for (source, bytes, hash, release, legacy) in candidates(archives, data, app.as_deref()) {
        let archive = match bytes.read() {
            None => continue,
            Some(Ok(archive)) => archive,
            Some(Err(problem)) => {
                problems.push(problem);
                continue;
            }
        };
        match source {
            Source::Bundled if declared && !update::runs_for(app.as_deref(), &archive) => {
                problems.push(Problem(format!("{} is another app's; it does not run", source.name())));
                continue;
            }
            Source::Given | Source::Bundled => app = app.or_else(|| update::package_of(&archive)),
            Source::Current | Source::LastGood => {
                if !update::runs_for(app.as_deref(), &archive) {
                    problems.push(Problem(format!("{} is another app's; it does not run", source.name())));
                    continue;
                }
            }
        }
        let message = Message {
            t,
            body: MessageBody::Load(Load { archive: archive.clone(), hash, bindings: bindings.clone() }),
        };
        match host.send(message) {
            HostOutput::Load(result) if result.ok => {
                // The earlier layout's last-good moves under its hash too.
                if source != Source::LastGood || legacy {
                    keep_last_good(data, &archive, release.as_ref(), problems);
                }
                return Some(Loaded { source, hash: result.hash, release });
            }
            HostOutput::Load(result) => problems.push(failure(source, &result)),
            HostOutput::None | HostOutput::Tick(_) => {
                problems.push(Problem(format!("{} got no load result", source.name())));
            }
        }
    }
    problems.push(Problem("nothing could be loaded; the window stays empty".into()));
    None
}

/// Makes `archive` the last-good one with the release it is: the archive
/// goes under its hash first, then the record replaces the old one in one
/// rename. Until then the old record names the old archive, which stays:
/// a crash or a failed write keeps the archive that last loaded.
fn keep_last_good(data: &DataDir, archive: &[u8], release: Option<&Release>, problems: &mut Vec<Problem>) {
    let record = LastGood::of(archive, release);
    let kept = write_atomically(&data.archive(&record.hash), archive)
        .and_then(|()| write_atomically(&data.last_good_record(), record.to_json().as_bytes()));
    match kept {
        Ok(()) => prune(data),
        Err(problem) => problems.push(problem),
    }
}

/// Removes the archives no record names. The earlier layout's last-good
/// goes only once a whole record names an archive that is there.
pub fn prune(data: &DataDir) {
    let named = Named::of(&stored(&data.current_release()), &stored(&data.last_good_record()));
    if named.last_good.as_ref().is_some_and(|hash| data.archive(hash).is_file()) {
        let _ = std::fs::remove_file(data.legacy_last_good());
    }
    let Ok(entries) = std::fs::read_dir(data.root().join("archives")) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let hash = path.file_stem().and_then(|stem| stem.to_str()).unwrap_or_default();
        if path.extension().is_some_and(|e| e == "dsnpkg") && !named.names(hash) {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn cannot_read(path: &Path, error: &std::io::Error) -> Problem {
    Problem(format!("cannot read {}: {error}", path.display()))
}

/// One problem for a failed load: its reason and the core's diagnostics.
fn failure(source: Source, result: &LoadResult) -> Problem {
    let mut text = format!("{} did not load", source.name());
    if let Some(reason) = result.reason {
        text.push_str(&format!(" ({reason:?})"));
    }
    for d in &result.diagnostics {
        text.push_str(&format!("\n  {} {:?}: {}", d.code, d.severity, d.message));
        if let Some(subject) = &d.subject {
            text.push_str(&format!(" [{subject}]"));
        }
    }
    Problem(text)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use desen_frame::{Frame, LoadFailure};
    use desen_shell::host::{Core, Reply};
    use desen_shell::raster::Raster;

    use desen_core::base::sha256::{sha256, to_hex};

    use super::*;
    use crate::storage::tests::TempDir;

    /// Accepts only archives starting with "good" and records every load.
    struct Picky(Rc<RefCell<Vec<Vec<u8>>>>);

    impl Core for Picky {
        fn send(&mut self, message: Message) -> Reply {
            let MessageBody::Load(load) = message.body else { return Reply::None };
            self.0.borrow_mut().push(load.archive.clone());
            let ok = load.archive.starts_with(b"good");
            Reply::Load(LoadResult {
                hash: [0; 32],
                ok,
                reason: (!ok).then_some(LoadFailure::Archive),
                diagnostics: Vec::new(),
            })
        }
    }

    struct NoRaster;

    impl Raster for NoRaster {
        fn render(&mut self, _: &Frame, _: &mut [u8]) {}
    }

    fn picky_host() -> (Host, Rc<RefCell<Vec<Vec<u8>>>>) {
        let seen = Rc::new(RefCell::new(Vec::new()));
        (Host::new(Box::new(Picky(seen.clone())), Box::new(NoRaster), Box::new(NoRaster)), seen)
    }

    type Loads = Rc<RefCell<Vec<(Vec<u8>, Option<Digest>)>>>;

    /// Accepts archives starting with "good" whose hash, when the load
    /// carries one, is theirs (as the core checks it first, 09 §7.3), and
    /// records each load's archive and hash.
    struct Checking(Loads);

    impl Core for Checking {
        fn send(&mut self, message: Message) -> Reply {
            let MessageBody::Load(load) = message.body else { return Reply::None };
            self.0.borrow_mut().push((load.archive.clone(), load.hash));
            let hash = sha256(&load.archive);
            let ok = load.archive.starts_with(b"good") && load.hash.is_none_or(|expected| expected == hash);
            Reply::Load(LoadResult {
                hash,
                ok,
                reason: (!ok).then_some(LoadFailure::Hash),
                diagnostics: Vec::new(),
            })
        }
    }

    fn checking_host() -> (Host, Loads) {
        let seen = Rc::new(RefCell::new(Vec::new()));
        (Host::new(Box::new(Checking(seen.clone())), Box::new(NoRaster), Box::new(NoRaster)), seen)
    }

    const BINDINGS: &[u8] = br#"{"desen":1,"package":"acme/notes","api":"https://api.example"}"#;

    fn build(bindings: &[u8]) -> Build {
        Build::new("https://registry.example/", bindings.to_vec(), desen_shell::update::Platform::Macos)
            .unwrap()
    }

    /// The release of `bytes` as the registry gave it for `build`.
    fn release_of(build: &Build, bytes: &[u8], version: &str) -> Release {
        Release {
            identity: build.identity().into(),
            version: version.into(),
            engine: "1.0".into(),
            hash: to_hex(&sha256(bytes)),
            build_engine: build.engine().into(),
            bindings_hash: build.bindings_hash().into(),
        }
    }

    /// Makes `bytes` the last-good archive, as a load keeps it.
    fn set_last_good(data: &DataDir, bytes: &[u8], release: Option<Release>) {
        let record = LastGood::of(bytes, release.as_ref());
        write_atomically(&data.archive(&record.hash), bytes).unwrap();
        write_atomically(&data.last_good_record(), record.to_json().as_bytes()).unwrap();
    }

    fn last_good_bytes(data: &DataDir) -> Vec<u8> {
        std::fs::read(data.last_good_archive().unwrap()).unwrap()
    }

    fn last_good_record(data: &DataDir) -> Option<LastGood> {
        LastGood::from_json(&std::fs::read(data.last_good_record()).ok()?)
    }

    fn keep_current(data: &DataDir, release: &Release, bytes: &[u8]) {
        write_atomically(&data.archive(&release.hash), bytes).unwrap();
        write_atomically(&data.current_release(), release.to_json().as_bytes()).unwrap();
    }

    /// A data folder with `last_good` (when given) and a bundled copy
    /// holding `bundled` (when given; else its path is missing).
    fn folder(name: &str, last_good: Option<&[u8]>, bundled: Option<&[u8]>) -> (TempDir, DataDir, PathBuf) {
        let temp = TempDir::new(name);
        let data = DataDir::new(temp.0.join("data"));
        std::fs::create_dir_all(data.root()).unwrap();
        if let Some(bytes) = last_good {
            set_last_good(&data, bytes, None);
        }
        let path = temp.0.join("app.dsnpkg");
        if let Some(bytes) = bundled {
            std::fs::write(&path, bytes).unwrap();
        }
        (temp, data, path)
    }

    #[test]
    fn explicit_bindings_follow_the_current_archive_and_each_fallback() {
        struct Bound(Rc<RefCell<Vec<Option<Vec<u8>>>>>);
        impl Core for Bound {
            fn send(&mut self, message: Message) -> Reply {
                let MessageBody::Load(load) = message.body else { return Reply::None };
                self.0.borrow_mut().push(load.bindings);
                Reply::Load(LoadResult {
                    hash: [0; 32],
                    ok: load.archive.starts_with(b"good"),
                    reason: None,
                    diagnostics: Vec::new(),
                })
            }
        }
        let (_temp, data, bundled) =
            folder("bindings-fallback", Some(b"broken previous"), Some(b"good bundled"));
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut host = Host::new(Box::new(Bound(seen.clone())), Box::new(NoRaster), Box::new(NoRaster));
        let archives = Archives {
            given: Some(b"broken given".to_vec()),
            bundled: Some(bundled),
            build: None,
            app: None,
        };
        let bindings = Some(b"developer bindings".to_vec());
        assert_eq!(
            load_with_bindings(&mut host, 1.0, archives, &data, &mut Vec::new(), bindings.clone()),
            Some(Source::Bundled)
        );
        assert_eq!(seen.borrow().as_slice(), [bindings.clone(), bindings.clone(), bindings]);
    }

    #[test]
    fn a_given_archive_that_loads_becomes_last_good() {
        // The bundled path is missing: a fallback is only read when its turn
        // comes, so a current archive that loads reports nothing about it.
        let (_temp, data, missing) = folder("load-given", None, None);
        let (mut host, seen) = picky_host();
        let mut problems = Vec::new();
        let archives =
            Archives { given: Some(b"good one".to_vec()), bundled: Some(missing), build: None, app: None };
        assert_eq!(load(&mut host, 1.0, archives, &data, &mut problems), Some(Source::Given));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(last_good_bytes(&data), b"good one");
        assert_eq!(last_good_record(&data).map(|r| r.release), Some(None), "no registry release");
        assert_eq!(seen.borrow().len(), 1);
    }

    #[test]
    fn the_bundled_archive_is_current_without_a_given_one() {
        // An app update shipped a new bundled archive: it runs, not the
        // archive that loaded last time, and becomes last-good.
        let (_temp, data, bundled) = folder("load-bundled", Some(b"good before"), Some(b"good new"));
        let (mut host, seen) = picky_host();
        let mut problems = Vec::new();
        let archives = Archives { given: None, bundled: Some(bundled), build: None, app: None };
        assert_eq!(load(&mut host, 1.0, archives, &data, &mut problems), Some(Source::Bundled));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(seen.borrow().as_slice(), [b"good new".to_vec()]);
        assert_eq!(last_good_bytes(&data), b"good new");
        assert!(
            !data.archive(&to_hex(&sha256(b"good before"))).exists(),
            "the old archive no record names goes"
        );
    }

    #[test]
    fn a_bundled_archive_that_does_not_load_falls_back_to_last_good_once() {
        let (_temp, data, bundled) = folder("load-bundled-bad", Some(b"good before"), Some(b"broken new"));
        let (mut host, seen) = picky_host();
        let mut problems = Vec::new();
        let archives = Archives { given: None, bundled: Some(bundled.clone()), build: None, app: None };
        assert_eq!(load(&mut host, 1.0, archives, &data, &mut problems), Some(Source::LastGood));
        assert_eq!(seen.borrow().as_slice(), [b"broken new".to_vec(), b"good before".to_vec()]);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].0.starts_with("the bundled archive did not load (Archive)"), "{problems:?}");
        assert_eq!(last_good_bytes(&data), b"good before", "last-good is kept");

        // With last-good broken too, the bundled copy is not tried again.
        set_last_good(&data, b"stale", None);
        let (mut host, seen) = picky_host();
        let mut problems = Vec::new();
        let archives = Archives { given: None, bundled: Some(bundled), build: None, app: None };
        assert_eq!(load(&mut host, 1.0, archives, &data, &mut problems), None);
        assert_eq!(seen.borrow().as_slice(), [b"broken new".to_vec(), b"stale".to_vec()]);
        assert_eq!(problems.len(), 3, "{problems:?}");
    }

    #[test]
    fn a_bad_given_archive_falls_back_to_last_good_then_the_bundle() {
        let (_temp, data, bundled) = folder("load-fallback", Some(b"good before"), Some(b"good bundled"));
        let (mut host, seen) = picky_host();
        let mut problems = Vec::new();
        let archives = Archives {
            given: Some(b"broken".to_vec()),
            bundled: Some(bundled.clone()),
            build: None,
            app: None,
        };
        assert_eq!(load(&mut host, 1.0, archives, &data, &mut problems), Some(Source::LastGood));
        assert_eq!(seen.borrow().as_slice(), [b"broken".to_vec(), b"good before".to_vec()]);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].0.starts_with("the given archive did not load (Archive)"), "{problems:?}");
        assert_eq!(last_good_bytes(&data), b"good before", "last-good is kept");

        set_last_good(&data, b"stale", None);
        let (mut host, seen) = picky_host();
        let archives =
            Archives { given: Some(b"broken".to_vec()), bundled: Some(bundled), build: None, app: None };
        assert_eq!(load(&mut host, 1.0, archives, &data, &mut Vec::new()), Some(Source::Bundled));
        assert_eq!(
            seen.borrow().as_slice(),
            [b"broken".to_vec(), b"stale".to_vec(), b"good bundled".to_vec()]
        );
        assert_eq!(last_good_bytes(&data), b"good bundled");
    }

    #[test]
    fn nothing_loadable_leaves_the_window_empty() {
        let (_temp, data, missing) = folder("load-empty", None, None);
        let (mut host, seen) = picky_host();
        let mut problems = Vec::new();
        let archives =
            Archives { given: Some(b"broken".to_vec()), bundled: Some(missing), build: None, app: None };
        assert_eq!(load(&mut host, 1.0, archives, &data, &mut problems), None);
        assert_eq!(seen.borrow().len(), 1, "a missing last-good and bundle are never sent");
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems[1].0.starts_with("cannot read"), "the bundle must be there: {problems:?}");
        assert!(data.last_good_archive().is_none());
        let (mut host, _) = picky_host();
        assert_eq!(load(&mut host, 1.0, Archives::default(), &data, &mut Vec::new()), None);
    }

    #[test]
    fn the_release_fetched_for_this_build_is_current_and_loads_with_its_hash() {
        let (_temp, data, bundled) = folder("load-current", Some(b"good before"), Some(b"good bundled"));
        let build = build(BINDINGS);
        let release = release_of(&build, b"good release", "1.2.0");
        keep_current(&data, &release, b"good release");
        let (mut host, seen) = checking_host();
        let mut problems = Vec::new();
        let archives = Archives { given: None, bundled: Some(bundled), build: Some(build), app: None };
        let loaded = load_release(&mut host, 1.0, archives, &data, &mut problems, None).unwrap();
        assert_eq!((loaded.source, loaded.release.as_ref()), (Source::Current, Some(&release)));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(seen.borrow().as_slice(), [(b"good release".to_vec(), release.digest())]);
        assert_eq!(last_good_bytes(&data), b"good release");
        assert_eq!(
            last_good_record(&data).and_then(|r| r.release),
            Some(release),
            "with the registry's release"
        );
    }

    #[test]
    fn a_release_fetched_for_another_build_is_not_run() {
        // The user installed a build with new bindings: what the old build
        // fetched stays out, and the new build's bundled copy runs.
        let (_temp, data, bundled) = folder("load-other-build", None, Some(b"good new bundled"));
        let old = build(BINDINGS);
        keep_current(&data, &release_of(&old, b"good old release", "1.1.0"), b"good old release");
        let new = build(br#"{"desen":1,"package":"acme/notes","api":"https://api2.example"}"#);
        let (mut host, seen) = checking_host();
        let archives = Archives { given: None, bundled: Some(bundled), build: Some(new), app: None };
        let loaded = load_release(&mut host, 1.0, archives, &data, &mut Vec::new(), None).unwrap();
        assert_eq!(loaded.source, Source::Bundled);
        assert_eq!(seen.borrow().as_slice(), [(b"good new bundled".to_vec(), None)]);
        assert_eq!(
            last_good_record(&data).map(|r| r.release),
            Some(None),
            "the bundled copy is no registry release"
        );
    }

    #[test]
    fn a_current_release_that_is_not_its_hash_falls_back_to_last_good_then_the_bundle() {
        let (_temp, data, bundled) = folder("load-current-bad", Some(b"good before"), Some(b"good bundled"));
        let build = build(BINDINGS);
        let release = release_of(&build, b"good release", "1.2.0");
        // The record's archive holds other bytes (a disk fault).
        write_atomically(&data.current_release(), release.to_json().as_bytes()).unwrap();
        write_atomically(&data.archive(&release.hash), b"good older bytes").unwrap();
        let (mut host, seen) = checking_host();
        let mut problems = Vec::new();
        let archives =
            Archives { given: None, bundled: Some(bundled.clone()), build: Some(build.clone()), app: None };
        let loaded = load_release(&mut host, 1.0, archives, &data, &mut problems, None).unwrap();
        assert_eq!(loaded.source, Source::LastGood, "{problems:?}");
        assert!(problems[0].0.starts_with("the current release did not load (Hash)"), "{problems:?}");
        assert_eq!(seen.borrow()[0], (b"good older bytes".to_vec(), release.digest()));
        assert_eq!(last_good_bytes(&data), b"good before", "the working last-good is kept");
        // Last-good broken too: the bundled copy, tried last.
        set_last_good(&data, b"broken", None);
        let (mut host, seen) = checking_host();
        let archives = Archives { given: None, bundled: Some(bundled), build: Some(build), app: None };
        let loaded = load_release(&mut host, 1.0, archives, &data, &mut Vec::new(), None).unwrap();
        assert_eq!(loaded.source, Source::Bundled);
        let order: Vec<Vec<u8>> = seen.borrow().iter().map(|(bytes, _)| bytes.clone()).collect();
        assert_eq!(order, [b"good older bytes".to_vec(), b"broken".to_vec(), b"good bundled".to_vec()]);
    }

    #[test]
    fn a_last_good_loads_with_the_hash_its_record_keeps() {
        let (_temp, data, bundled) = folder("load-last-good-release", None, Some(b"broken bundled"));
        let build = build(BINDINGS);
        let release = release_of(&build, b"good release", "1.2.0");
        set_last_good(&data, b"good release", Some(release.clone()));
        let (mut host, seen) = checking_host();
        let archives =
            Archives { given: None, bundled: Some(bundled), build: Some(build.clone()), app: None };
        let loaded = load_release(&mut host, 1.0, archives, &data, &mut Vec::new(), None).unwrap();
        assert_eq!(loaded.source, Source::LastGood);
        assert_eq!(seen.borrow()[1], (b"good release".to_vec(), release.digest()));
        // Bytes that are not the recorded ones do not load as them.
        std::fs::write(data.archive(&release.hash), b"good but other").unwrap();
        let (mut host, _) = checking_host();
        let archives = Archives { given: None, bundled: None, build: Some(build), app: None };
        assert_eq!(load_release(&mut host, 1.0, archives, &data, &mut Vec::new(), None), None);
    }

    #[test]
    fn a_record_that_cannot_be_written_keeps_the_last_good_that_loaded() {
        use std::os::unix::fs::PermissionsExt;
        // The bundled copy loaded before; now the first registry release
        // loads, and its record cannot be written (a full or read-only
        // disk): the old pair stays whole.
        let (_temp, data, bundled) =
            folder("load-record-fails", Some(b"good bundled before"), Some(b"good bundled"));
        let build = build(BINDINGS);
        let release = release_of(&build, b"good release", "1.2.0");
        keep_current(&data, &release, b"good release");
        let before = std::fs::read(data.last_good_record()).unwrap();
        std::fs::set_permissions(data.root(), std::fs::Permissions::from_mode(0o500)).unwrap();
        let (mut host, _) = checking_host();
        let mut problems = Vec::new();
        let archives =
            Archives { given: None, bundled: Some(bundled.clone()), build: Some(build.clone()), app: None };
        let loaded = load_release(&mut host, 1.0, archives, &data, &mut problems, None);
        std::fs::set_permissions(data.root(), std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(loaded.map(|l| l.source), Some(Source::Current));
        assert!(problems.iter().any(|p| p.0.contains("last-good.json")), "{problems:?}");
        assert_eq!(std::fs::read(data.last_good_record()).unwrap(), before, "the old record");
        assert_eq!(last_good_bytes(&data), b"good bundled before", "names the old archive, still there");
        // With the current release and the bundled copy gone, the old
        // last-good runs, with its own hash.
        std::fs::remove_file(data.current_release()).unwrap();
        std::fs::remove_file(&bundled).unwrap();
        let (mut host, seen) = checking_host();
        let archives = Archives { given: None, bundled: None, build: Some(build), app: None };
        let loaded = load_release(&mut host, 1.0, archives, &data, &mut Vec::new(), None).unwrap();
        assert_eq!(loaded.source, Source::LastGood);
        let old = b"good bundled before".to_vec();
        assert_eq!(seen.borrow().as_slice(), [(old.clone(), Some(sha256(&old)))]);
    }

    #[test]
    fn a_record_that_is_not_whole_runs_no_archive() {
        let (_temp, data, bundled) = folder("load-bad-record", None, Some(b"good bundled"));
        let build = build(BINDINGS);
        let release = release_of(&build, b"good release", "1.2.0");
        write_atomically(&data.archive(&release.hash), b"good release").unwrap();
        // The earlier layout's file is there too: a broken record is not a
        // missing one, and does not fall back to it.
        std::fs::write(data.legacy_last_good(), b"good legacy").unwrap();
        for bad in [
            "{".to_string(),
            "{}".to_string(),
            format!(r#"{{"hash":"{}","release":{{}}}}"#, release.hash),
            format!(r#"{{"hash":"{}","release":{}}}"#, "0".repeat(64), release.to_json()),
        ] {
            std::fs::write(data.last_good_record(), &bad).unwrap();
            let (mut host, seen) = checking_host();
            let missing = Some(PathBuf::from("/nonexistent/app.dsnpkg"));
            let archives = Archives { given: None, bundled: missing, build: Some(build.clone()), app: None };
            assert_eq!(load_release(&mut host, 1.0, archives, &data, &mut Vec::new(), None), None, "{bad}");
            assert!(seen.borrow().is_empty(), "nothing loads as last-good: {bad}");
        }
        let (mut host, seen) = checking_host();
        let archives = Archives { given: None, bundled: Some(bundled), build: Some(build), app: None };
        let loaded = load_release(&mut host, 1.0, archives, &data, &mut Vec::new(), None).unwrap();
        assert_eq!(loaded.source, Source::Bundled);
        assert_eq!(seen.borrow().as_slice(), [(b"good bundled".to_vec(), None)]);
    }

    #[test]
    fn a_registry_last_good_of_another_build_is_not_run() {
        // The last release loaded for the old build; the user installs a
        // build with new bindings, or with a new engine, whose current
        // release is missing or broken.
        for label in ["bindings", "engine", "broken current"] {
            let (_temp, data, bundled) = folder("load-other-last-good", None, Some(b"broken bundled"));
            let old = build(BINDINGS);
            let mut release = release_of(&old, b"good old release", "1.1.0");
            if label == "engine" {
                release.build_engine = "0.9.0".into();
            }
            set_last_good(&data, b"good old release", Some(release.clone()));
            let new = match label {
                "bindings" => build(br#"{"desen":1,"package":"acme/notes","api":"https://api2.example"}"#),
                _ => build(BINDINGS),
            };
            if label == "broken current" {
                // The same build's last-good still runs after a broken
                // current release.
                let current = release_of(&new, b"good current", "1.2.0");
                write_atomically(&data.current_release(), current.to_json().as_bytes()).unwrap();
                write_atomically(&data.archive(&current.hash), b"broken").unwrap();
            }
            let (mut host, seen) = checking_host();
            let archives = Archives { given: None, bundled: Some(bundled), build: Some(new), app: None };
            let loaded =
                load_release(&mut host, 1.0, archives, &data, &mut Vec::new(), None).map(|l| l.source);
            let tried: Vec<Vec<u8>> = seen.borrow().iter().map(|(bytes, _)| bytes.clone()).collect();
            if label == "broken current" {
                assert_eq!(loaded, Some(Source::LastGood), "{label}");
                assert_eq!(tried, [b"broken".to_vec(), b"good old release".to_vec()], "{label}");
            } else {
                assert_eq!(loaded, None, "{label}");
                assert_eq!(tried, [b"broken bundled".to_vec()], "{label}: only the bundled copy");
            }
        }
    }

    /// A data folder as the macOS shell before the release check left it:
    /// `last-good.dsnpkg` and no record.
    fn earlier_layout(name: &str, last_good: &[u8]) -> (TempDir, DataDir) {
        let temp = TempDir::new(name);
        let data = DataDir::new(temp.0.join("data"));
        std::fs::create_dir_all(data.storage()).unwrap();
        std::fs::write(data.legacy_last_good(), last_good).unwrap();
        std::fs::write(data.storage().join("ab".repeat(32)), b"a stored value").unwrap();
        (temp, data)
    }

    #[test]
    fn the_earlier_layouts_last_good_still_runs_and_moves_under_its_hash() {
        let (_temp, data) = earlier_layout("load-legacy", b"good legacy");
        let (mut host, seen) = checking_host();
        let mut problems = Vec::new();
        let missing = Some(PathBuf::from("/nonexistent/app.dsnpkg"));
        let archives =
            Archives { given: Some(b"broken given".to_vec()), bundled: missing, build: None, app: None };
        let loaded = load_release(&mut host, 1.0, archives, &data, &mut problems, None).unwrap();
        assert_eq!(loaded.source, Source::LastGood, "{problems:?}");
        assert_eq!(seen.borrow()[1], (b"good legacy".to_vec(), None), "never a registry release");
        assert_eq!(
            last_good_record(&data),
            Some(LastGood { hash: to_hex(&sha256(b"good legacy")), package: None, release: None })
        );
        assert_eq!(last_good_bytes(&data), b"good legacy");
        assert!(!data.legacy_last_good().exists(), "the earlier file goes once its record is kept");
        assert!(data.storage().join("ab".repeat(32)).exists(), "stored values stay");
        // From now on it loads with its hash.
        let (mut host, seen) = checking_host();
        let archives =
            Archives { given: Some(b"broken given".to_vec()), bundled: None, build: None, app: None };
        load_release(&mut host, 1.0, archives, &data, &mut Vec::new(), None).unwrap();
        assert_eq!(seen.borrow()[1], (b"good legacy".to_vec(), Some(sha256(b"good legacy"))));
    }

    #[test]
    fn the_earlier_layouts_last_good_stays_until_a_record_is_kept() {
        use std::os::unix::fs::PermissionsExt;
        let (_temp, data) = earlier_layout("load-legacy-kept", b"good legacy");
        // A new archive loads but its record cannot be written: the earlier
        // file is the only last-good there is, and stays.
        std::fs::create_dir_all(data.root().join("archives")).unwrap();
        std::fs::set_permissions(data.root(), std::fs::Permissions::from_mode(0o500)).unwrap();
        let (mut host, _) = checking_host();
        let mut problems = Vec::new();
        let archives =
            Archives { given: Some(b"good given".to_vec()), bundled: None, build: None, app: None };
        let loaded = load_release(&mut host, 1.0, archives, &data, &mut problems, None);
        std::fs::set_permissions(data.root(), std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(loaded.map(|l| l.source), Some(Source::Given));
        assert!(!problems.is_empty());
        assert_eq!(std::fs::read(data.legacy_last_good()).unwrap(), b"good legacy");
        // The next broken open still has it.
        let (mut host, seen) = checking_host();
        let archives = Archives { given: Some(b"broken".to_vec()), bundled: None, build: None, app: None };
        assert_eq!(
            load_release(&mut host, 1.0, archives, &data, &mut Vec::new(), None).map(|l| l.source),
            Some(Source::LastGood)
        );
        assert_eq!(seen.borrow()[1].0, b"good legacy".to_vec());
    }

    /// An archive of the package `name`; `note` makes two of one package differ.
    fn package(name: &str, note: &str) -> Vec<u8> {
        use desen_core::base::archive::{Archive as Packed, Entry};
        let manifest =
            format!("desen 1\n\npackage {name}\n  version: \"1.0.0\"\n  engine: \"1.0\"\n  entry: home\n");
        let page =
            format!("page home\n\nthing home\n  geometry.size: 100\n  structure.screen: true\n# {note}\n");
        Packed::from_entries(vec![
            Entry { path: "package.dsn".into(), bytes: manifest.into_bytes() },
            Entry { path: "pages/home.dsn".into(), bytes: page.into_bytes() },
        ])
        .unwrap()
        .to_bytes()
    }

    /// Loads every archive but `refused`, and records each load and its hash.
    struct Refusing(Vec<u8>, Loads);

    impl Core for Refusing {
        fn send(&mut self, message: Message) -> Reply {
            let MessageBody::Load(load) = message.body else { return Reply::None };
            self.1.borrow_mut().push((load.archive.clone(), load.hash));
            let ok = load.archive != self.0;
            Reply::Load(LoadResult {
                hash: sha256(&load.archive),
                ok,
                reason: (!ok).then_some(LoadFailure::Check),
                diagnostics: Vec::new(),
            })
        }
    }

    fn refusing_host(refused: &[u8]) -> (Host, Loads) {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let core = Refusing(refused.to_vec(), seen.clone());
        (Host::new(Box::new(core), Box::new(NoRaster), Box::new(NoRaster)), seen)
    }

    #[test]
    fn a_folder_that_ran_one_app_never_runs_its_archive_for_another() {
        let (a, b) = (package("acme/a", "a"), package("acme/b", "b"));
        let temp = TempDir::new("load-two-apps");
        let data = DataDir::new(temp.0.join("data"));
        set_last_good(&data, &a, None);
        assert_eq!(last_good_record(&data).and_then(|r| r.package).as_deref(), Some("acme/a"));
        let run = |given: Option<&[u8]>, bindings: Option<&[u8]>| {
            let (mut host, seen) = refusing_host(&b);
            let mut problems = Vec::new();
            let archives =
                Archives { given: given.map(<[u8]>::to_vec), bundled: None, build: None, app: None };
            let loaded =
                load_release(&mut host, 1.0, archives, &data, &mut problems, bindings.map(<[u8]>::to_vec));
            let loads =
                seen.borrow().iter().map(|(bytes, hash)| (bytes.clone(), hash.is_some())).collect::<Vec<_>>();
            (loaded.map(|l| l.source), loads)
        };
        // The same source now gives B, which does not load: A's archive is not B's.
        assert_eq!(run(Some(&b), None), (None, vec![(b.clone(), false)]));
        // B's bindings name it although nothing is given.
        assert_eq!(run(None, Some(br#"{"desen":1,"package":"acme/b"}"#)), (None, vec![]));
        // Nothing tells which app this is (offline, no bindings): the folder's own app runs.
        assert_eq!(run(None, None), (Some(Source::LastGood), vec![(a.clone(), true)]));
        // A broken copy of A still falls back to A.
        let broken_a = package("acme/a", "broken");
        let (mut host, seen) = refusing_host(&broken_a);
        let archives = Archives { given: Some(broken_a.clone()), bundled: None, build: None, app: None };
        let loaded = load_release(&mut host, 1.0, archives, &data, &mut Vec::new(), None);
        assert_eq!(loaded.map(|l| l.source), Some(Source::LastGood));
        assert_eq!(seen.borrow()[1], (a.clone(), Some(sha256(&a))));
    }

    #[test]
    fn the_earlier_layouts_last_good_runs_only_for_its_own_app() {
        let (a, b) = (package("acme/a", "a"), package("acme/b", "b"));
        let (_temp, data) = earlier_layout("load-legacy-two-apps", &a);
        let (mut host, seen) = refusing_host(&b);
        let mut problems = Vec::new();
        let archives = Archives { given: Some(b.clone()), bundled: None, build: None, app: None };
        assert_eq!(load_release(&mut host, 1.0, archives, &data, &mut problems, None), None);
        assert_eq!(seen.borrow().len(), 1, "only B's own archive is tried");
        assert!(
            problems.iter().any(|p| p.0 == "the last archive that loaded is another app's; it does not run"),
            "{problems:?}"
        );
        assert_eq!(std::fs::read(data.legacy_last_good()).unwrap(), a, "another app leaves it");
    }

    /// A data folder whose last-good is `last_good` (`earlier`: in the earlier
    /// layout), and a bundled copy `bundled` beside it.
    fn bundled_beside(
        name: &str,
        last_good: &[u8],
        earlier: bool,
        bundled: &[u8],
    ) -> (TempDir, DataDir, PathBuf) {
        let (temp, data) = earlier_layout(name, last_good);
        if !earlier {
            std::fs::remove_file(data.legacy_last_good()).unwrap();
            set_last_good(&data, last_good, None);
        }
        let path = temp.0.join("app.dsnpkg");
        std::fs::write(&path, bundled).unwrap();
        (temp, data, path)
    }

    #[test]
    fn a_bundled_app_without_bindings_never_runs_another_apps_last_good() {
        let (a, b) = (package("acme/a", "a"), package("acme/b", "b"));
        for earlier in [false, true] {
            let (_temp, data, path) = bundled_beside("load-bundled-two-apps", &a, earlier, &b);
            let (mut host, seen) = refusing_host(&b);
            let mut problems = Vec::new();
            let archives = Archives { given: None, bundled: Some(path), build: None, app: None };
            assert_eq!(load_release(&mut host, 1.0, archives, &data, &mut problems, None), None, "{earlier}");
            assert_eq!(
                seen.borrow().len(),
                1,
                "earlier {earlier}: B's own copy only, read when its turn came"
            );
            assert!(
                problems.iter().any(|p| p.0.ends_with("is another app's; it does not run")),
                "{problems:?}"
            );
        }
    }

    #[test]
    fn a_record_that_names_the_app_does_not_run_another_packages_archive() {
        let (a, b) = (package("acme/a", "a"), package("acme/b", "b"));
        let temp = TempDir::new("load-lying-record");
        let data = DataDir::new(temp.0.join("data"));
        write_atomically(&data.archive(&to_hex(&sha256(&a))), &a).unwrap();
        let lying = LastGood { hash: to_hex(&sha256(&a)), package: Some("acme/b".into()), release: None };
        write_atomically(&data.last_good_record(), lying.to_json().as_bytes()).unwrap();
        let (mut host, seen) = refusing_host(&b);
        let mut problems = Vec::new();
        let archives = Archives { given: None, bundled: None, build: None, app: None };
        let bindings = br#"{"desen":1,"package":"acme/b"}"#.to_vec();
        assert_eq!(load_release(&mut host, 1.0, archives, &data, &mut problems, Some(bindings)), None);
        assert!(seen.borrow().is_empty(), "A's bytes are not B's, whatever the record says");
    }

    #[test]
    fn bindings_that_name_no_valid_package_tell_nothing_and_still_go_with_the_load() {
        let (a, b) = (package("acme/a", "a"), package("acme/b", "b"));
        for name in ["/", "acme/", "Acme/b"] {
            let temp = TempDir::new("load-invalid-bindings");
            let data = DataDir::new(temp.0.join("data"));
            set_last_good(&data, &a, None);
            let bindings = format!(r#"{{"desen":1,"package":"{name}"}}"#).into_bytes();
            // The given B does not load: the bindings do not make A's archive B's.
            let (mut host, seen) = refusing_host(&b);
            let archives = Archives { given: Some(b.clone()), bundled: None, build: None, app: None };
            let loaded =
                load_release(&mut host, 1.0, archives, &data, &mut Vec::new(), Some(bindings.clone()));
            assert_eq!((loaded, seen.borrow().len()), (None, 1), "{name}");
            // A B that loads runs, with those bindings.
            let (mut host, seen) = refusing_host(b"");
            let archives = Archives { given: Some(b.clone()), bundled: None, build: None, app: None };
            let loaded =
                load_release(&mut host, 1.0, archives, &data, &mut Vec::new(), Some(bindings.clone()));
            assert_eq!(loaded.map(|l| l.source), Some(Source::Given), "{name}");
            assert_eq!(seen.borrow()[0].0, b);
            // B is now the last good one: a broken B falls back to it, the archive telling the app.
            let broken = package("acme/b", "broken");
            let (mut host, seen) = refusing_host(&broken);
            let archives = Archives { given: Some(broken.clone()), bundled: None, build: None, app: None };
            let loaded = load_release(&mut host, 1.0, archives, &data, &mut Vec::new(), Some(bindings));
            assert_eq!(loaded.map(|l| l.source), Some(Source::LastGood), "{name}");
            assert_eq!(seen.borrow()[1].0, b, "{name}");
        }
    }

    #[test]
    fn an_opened_app_package_with_a_missing_or_broken_archive_runs_its_own_last_good_one() {
        use crate::app_package::{ARCHIVE, AppPackage, CONFIG};
        let (a, b) = (package("acme/a", "a"), package("acme/b", "b"));
        for (label, archive) in [("missing", None), ("broken", Some(b"broken archive".to_vec()))] {
            let temp = TempDir::new("load-raw-package");
            let dir = temp.0.join("A.desen");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(CONFIG), br#"{"desen":1,"package":"acme/a"}"#).unwrap();
            if let Some(bytes) = &archive {
                std::fs::write(dir.join(ARCHIVE), bytes).unwrap();
            }
            let opened = AppPackage::open(&dir).unwrap();
            let data = opened.data(&temp.0);
            set_last_good(&data, &a, None);
            let run = |data: &DataDir| {
                let (mut host, seen) = refusing_host(b"broken archive");
                let archives = Archives {
                    given: None,
                    bundled: Some(opened.archive.clone()),
                    build: None,
                    app: Some(opened.identity.clone()),
                };
                let loaded =
                    load_release(&mut host, 1.0, archives, data, &mut Vec::new(), opened.bindings.clone());
                let loads = seen.borrow().iter().map(|(bytes, _)| bytes.clone()).collect::<Vec<_>>();
                (loaded.map(|l| l.source), loads)
            };
            let (source, loads) = run(&data);
            assert_eq!(source, Some(Source::LastGood), "{label}");
            assert_eq!(loads.last(), Some(&a), "{label}");
            // Another app's archive kept in its folder does not run for it.
            set_last_good(&data, &b, None);
            let (source, loads) = run(&data);
            assert_eq!(source, None, "{label}");
            assert!(!loads.contains(&b), "{label}");
        }
    }

    #[test]
    fn an_app_package_whose_archive_is_another_package_runs_its_own_last_good_one() {
        use crate::app_package::{ARCHIVE, AppPackage, BINDINGS, CONFIG};
        let (a, b) = (package("acme/a", "a"), package("acme/b", "b"));
        let temp = TempDir::new("load-raw-package-other-archive");
        let dir = temp.0.join("A.desen");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(CONFIG), br#"{"desen":1,"package":"acme/a"}"#).unwrap();
        std::fs::write(dir.join(BINDINGS), br#"{"desen":1,"package":"acme/a"}"#).unwrap();
        std::fs::write(dir.join(ARCHIVE), &b).unwrap();
        let opened = AppPackage::open(&dir).unwrap();
        let data = opened.data(&temp.0);
        set_last_good(&data, &a, None);
        let (mut host, seen) = refusing_host(b"");
        let mut problems = Vec::new();
        let archives = Archives {
            given: None,
            bundled: Some(opened.archive.clone()),
            build: None,
            app: Some(opened.identity.clone()),
        };
        let loaded = load_release(&mut host, 1.0, archives, &data, &mut problems, opened.bindings.clone());
        assert_eq!(loaded.map(|l| l.source), Some(Source::LastGood), "{problems:?}");
        assert_eq!(
            seen.borrow().iter().map(|(bytes, _)| bytes.clone()).collect::<Vec<_>>(),
            std::slice::from_ref(&a),
            "B never loads"
        );
        assert!(
            problems.iter().any(|p| p.0 == "the bundled archive is another app's; it does not run"),
            "{problems:?}"
        );
        // A developer's run (no deployment data) still learns the app from what it ships.
        let (mut host, seen) = refusing_host(b"");
        let archives =
            Archives { given: None, bundled: Some(opened.archive.clone()), build: None, app: None };
        let loaded = load_release(&mut host, 1.0, archives, &data, &mut Vec::new(), None);
        assert_eq!((loaded.map(|l| l.source), seen.borrow()[0].0.clone()), (Some(Source::Bundled), b));
    }
}
