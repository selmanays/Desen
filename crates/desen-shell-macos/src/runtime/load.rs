//! Which archive the window runs (09 §7.3, §7.4). The current archive is
//! the one given to the app, else the copy bundled with it: the bundled
//! copy is current on a first launch and whenever the service has not
//! answered. When the current archive does not load, the shell tries the
//! last archive that loaded on this device, then the bundled copy unless
//! it was the current one; with none of them loadable, an empty window. A
//! fallback is read from disk only when its turn comes. A successful load
//! becomes the last-good archive.

#![forbid(unsafe_code)]

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use desen_frame::{Load, LoadResult, Message, MessageBody};
use desen_shell::host::{Host, HostOutput};

use super::Problem;
use super::storage::{DataDir, write_atomically};

/// Where a loaded archive came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Given to the app (`--package`, `--archive`): the current archive.
    Given,
    /// The last archive that loaded on this device.
    LastGood,
    /// The copy inside the app bundle (`app.dsnpkg`): the current archive
    /// when none is given, else the last fallback.
    Bundled,
}

impl Source {
    fn name(self) -> &'static str {
        match self {
            Source::Given => "the given archive",
            Source::LastGood => "the last archive that loaded",
            Source::Bundled => "the bundled archive",
        }
    }
}

/// The archives an app can start from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Archives {
    pub given: Option<Vec<u8>>,
    /// The path of the bundle's `app.dsnpkg`, when the app has one.
    pub bundled: Option<PathBuf>,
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

/// The candidates in the order they are tried: the current archive, the
/// last-good one, and the bundled copy when it was not current.
fn candidates(archives: Archives, last_good: PathBuf) -> Vec<(Source, Bytes)> {
    let mut candidates = Vec::with_capacity(3);
    let mut bundled = archives.bundled.map(|path| (Source::Bundled, Bytes::File(path)));
    match archives.given {
        Some(given) => candidates.push((Source::Given, Bytes::Here(given))),
        None => candidates.extend(bundled.take()),
    }
    candidates.push((Source::LastGood, Bytes::Optional(last_good)));
    candidates.extend(bundled);
    candidates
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
    let last_good = data.last_good();
    for (source, bytes) in candidates(archives, last_good.clone()) {
        let archive = match bytes.read() {
            None => continue,
            Some(Ok(archive)) => archive,
            Some(Err(problem)) => {
                problems.push(problem);
                continue;
            }
        };
        let message = Message {
            t,
            body: MessageBody::Load(Load {
                archive: archive.clone(),
                hash: None,
                bindings: bindings.clone(),
            }),
        };
        match host.send(message) {
            HostOutput::Load(result) if result.ok => {
                if source != Source::LastGood
                    && let Err(problem) = write_atomically(&last_good, &archive)
                {
                    problems.push(problem);
                }
                return Some(source);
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

    use super::super::storage::tests::TempDir;
    use super::*;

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
        let archives = Archives { given: Some(b"broken given".to_vec()), bundled: Some(bundled) };
        let bindings = Some(b"developer bindings".to_vec());
        assert_eq!(
            load_with_bindings(&mut host, 1.0, archives, &data, &mut Vec::new(), bindings.clone()),
            Some(Source::Bundled)
        );
        assert_eq!(seen.borrow().as_slice(), [bindings.clone(), bindings.clone(), bindings]);
    }

    /// A data folder with `last_good` (when given) and a bundled copy
    /// holding `bundled` (when given; else its path is missing).
    fn folder(name: &str, last_good: Option<&[u8]>, bundled: Option<&[u8]>) -> (TempDir, DataDir, PathBuf) {
        let temp = TempDir::new(name);
        let data = DataDir::new(temp.0.join("data"));
        std::fs::create_dir_all(data.root()).unwrap();
        if let Some(bytes) = last_good {
            std::fs::write(data.last_good(), bytes).unwrap();
        }
        let path = temp.0.join("app.dsnpkg");
        if let Some(bytes) = bundled {
            std::fs::write(&path, bytes).unwrap();
        }
        (temp, data, path)
    }

    #[test]
    fn a_given_archive_that_loads_becomes_last_good() {
        // The bundled path is missing: a fallback is only read when its turn
        // comes, so a current archive that loads reports nothing about it.
        let (_temp, data, missing) = folder("load-given", None, None);
        let (mut host, seen) = picky_host();
        let mut problems = Vec::new();
        let archives = Archives { given: Some(b"good one".to_vec()), bundled: Some(missing) };
        assert_eq!(load(&mut host, 1.0, archives, &data, &mut problems), Some(Source::Given));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(std::fs::read(data.last_good()).unwrap(), b"good one");
        assert_eq!(seen.borrow().len(), 1);
    }

    #[test]
    fn the_bundled_archive_is_current_without_a_given_one() {
        // An app update shipped a new bundled archive: it runs, not the
        // archive that loaded last time, and becomes last-good.
        let (_temp, data, bundled) = folder("load-bundled", Some(b"good before"), Some(b"good new"));
        let (mut host, seen) = picky_host();
        let mut problems = Vec::new();
        let archives = Archives { given: None, bundled: Some(bundled) };
        assert_eq!(load(&mut host, 1.0, archives, &data, &mut problems), Some(Source::Bundled));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(seen.borrow().as_slice(), [b"good new".to_vec()]);
        assert_eq!(std::fs::read(data.last_good()).unwrap(), b"good new");
    }

    #[test]
    fn a_bundled_archive_that_does_not_load_falls_back_to_last_good_once() {
        let (_temp, data, bundled) = folder("load-bundled-bad", Some(b"good before"), Some(b"broken new"));
        let (mut host, seen) = picky_host();
        let mut problems = Vec::new();
        let archives = Archives { given: None, bundled: Some(bundled.clone()) };
        assert_eq!(load(&mut host, 1.0, archives, &data, &mut problems), Some(Source::LastGood));
        assert_eq!(seen.borrow().as_slice(), [b"broken new".to_vec(), b"good before".to_vec()]);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].0.starts_with("the bundled archive did not load (Archive)"), "{problems:?}");
        assert_eq!(std::fs::read(data.last_good()).unwrap(), b"good before", "last-good is kept");

        // With last-good broken too, the bundled copy is not tried again.
        std::fs::write(data.last_good(), b"stale").unwrap();
        let (mut host, seen) = picky_host();
        let mut problems = Vec::new();
        let archives = Archives { given: None, bundled: Some(bundled) };
        assert_eq!(load(&mut host, 1.0, archives, &data, &mut problems), None);
        assert_eq!(seen.borrow().as_slice(), [b"broken new".to_vec(), b"stale".to_vec()]);
        assert_eq!(problems.len(), 3, "{problems:?}");
    }

    #[test]
    fn a_bad_given_archive_falls_back_to_last_good_then_the_bundle() {
        let (_temp, data, bundled) = folder("load-fallback", Some(b"good before"), Some(b"good bundled"));
        let (mut host, seen) = picky_host();
        let mut problems = Vec::new();
        let archives = Archives { given: Some(b"broken".to_vec()), bundled: Some(bundled.clone()) };
        assert_eq!(load(&mut host, 1.0, archives, &data, &mut problems), Some(Source::LastGood));
        assert_eq!(seen.borrow().as_slice(), [b"broken".to_vec(), b"good before".to_vec()]);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].0.starts_with("the given archive did not load (Archive)"), "{problems:?}");
        assert_eq!(std::fs::read(data.last_good()).unwrap(), b"good before", "last-good is kept");

        std::fs::write(data.last_good(), b"stale").unwrap();
        let (mut host, seen) = picky_host();
        let archives = Archives { given: Some(b"broken".to_vec()), bundled: Some(bundled) };
        assert_eq!(load(&mut host, 1.0, archives, &data, &mut Vec::new()), Some(Source::Bundled));
        assert_eq!(
            seen.borrow().as_slice(),
            [b"broken".to_vec(), b"stale".to_vec(), b"good bundled".to_vec()]
        );
        assert_eq!(std::fs::read(data.last_good()).unwrap(), b"good bundled");
    }

    #[test]
    fn nothing_loadable_leaves_the_window_empty() {
        let (_temp, data, missing) = folder("load-empty", None, None);
        let (mut host, seen) = picky_host();
        let mut problems = Vec::new();
        let archives = Archives { given: Some(b"broken".to_vec()), bundled: Some(missing) };
        assert_eq!(load(&mut host, 1.0, archives, &data, &mut problems), None);
        assert_eq!(seen.borrow().len(), 1, "a missing last-good and bundle are never sent");
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems[1].0.starts_with("cannot read"), "the bundle must be there: {problems:?}");
        assert!(!data.last_good().exists());
        let (mut host, _) = picky_host();
        assert_eq!(load(&mut host, 1.0, Archives::default(), &data, &mut Vec::new()), None);
    }
}
