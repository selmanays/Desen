//! Which archive the window runs (09 §7.3): the one given to the app, else
//! the last archive that loaded on this device, else the copy bundled with
//! the app; with none of them loadable, an empty window. A successful load
//! becomes the last-good archive.

#![forbid(unsafe_code)]

use std::path::PathBuf;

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
    /// The copy inside the app bundle (`app.dsnpkg`).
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
    let last_good = data.last_good();
    let candidates = [
        (Source::Given, archives.given.map(Ok)),
        (Source::LastGood, last_good.exists().then(|| read(&last_good))),
        (Source::Bundled, archives.bundled.map(|path| read(&path))),
    ];
    for (source, archive) in candidates {
        let archive = match archive {
            None => continue,
            Some(Ok(archive)) => archive,
            Some(Err(problem)) => {
                problems.push(problem);
                continue;
            }
        };
        let message = Message {
            t,
            body: MessageBody::Load(Load { archive: archive.clone(), hash: None, bindings: None }),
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

fn read(path: &std::path::Path) -> Result<Vec<u8>, Problem> {
    std::fs::read(path).map_err(|e| Problem(format!("cannot read {}: {e}", path.display())))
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
    fn a_given_archive_that_loads_becomes_last_good() {
        let temp = TempDir::new("load-given");
        let data = DataDir::new(temp.0.clone());
        let (mut host, seen) = picky_host();
        let mut problems = Vec::new();
        let archives = Archives { given: Some(b"good one".to_vec()), bundled: None };
        assert_eq!(load(&mut host, 1.0, archives, &data, &mut problems), Some(Source::Given));
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(std::fs::read(data.last_good()).unwrap(), b"good one");
        assert_eq!(seen.borrow().len(), 1);
    }

    #[test]
    fn a_bad_archive_falls_back_to_last_good_then_the_bundle() {
        let temp = TempDir::new("load-fallback");
        let data = DataDir::new(temp.0.join("data"));
        std::fs::create_dir_all(data.root()).unwrap();
        std::fs::write(data.last_good(), b"good before").unwrap();
        let bundled = temp.0.join("app.dsnpkg");
        std::fs::write(&bundled, b"good bundled").unwrap();
        let (mut host, seen) = picky_host();
        let mut problems = Vec::new();
        let archives = Archives { given: Some(b"broken".to_vec()), bundled: Some(bundled.clone()) };
        assert_eq!(load(&mut host, 1.0, archives, &data, &mut problems), Some(Source::LastGood));
        assert_eq!(seen.borrow().as_slice(), [b"broken".to_vec(), b"good before".to_vec()]);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].0.starts_with("the given archive did not load (Archive)"), "{problems:?}");
        assert_eq!(std::fs::read(data.last_good()).unwrap(), b"good before", "last-good is kept");

        std::fs::write(data.last_good(), b"stale").unwrap();
        let (mut host, _) = picky_host();
        let archives = Archives { given: Some(b"broken".to_vec()), bundled: Some(bundled) };
        assert_eq!(load(&mut host, 1.0, archives, &data, &mut Vec::new()), Some(Source::Bundled));
        assert_eq!(std::fs::read(data.last_good()).unwrap(), b"good bundled");
    }

    #[test]
    fn nothing_loadable_leaves_the_window_empty() {
        let temp = TempDir::new("load-empty");
        let data = DataDir::new(temp.0.clone());
        let (mut host, seen) = picky_host();
        let mut problems = Vec::new();
        let archives =
            Archives { given: Some(b"broken".to_vec()), bundled: Some(temp.0.join("missing.dsnpkg")) };
        assert_eq!(load(&mut host, 1.0, archives, &data, &mut problems), None);
        assert_eq!(seen.borrow().len(), 1, "the missing bundle is never sent");
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(!data.last_good().exists());
        let (mut host, _) = picky_host();
        assert_eq!(load(&mut host, 1.0, Archives::default(), &data, &mut Vec::new()), None);
    }
}
