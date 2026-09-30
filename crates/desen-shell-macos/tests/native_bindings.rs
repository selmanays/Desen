//! Native app bindings reach every design candidate unchanged. A test-only
//! legacy constructor facade keeps the same source compilable on the base:
//! current Session's inherent method wins, while the old Session constructor
//! exposes the base product's real Load.bindings=None behavior.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout)]

use std::cell::RefCell;
use std::ffi::OsString;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use desen_core::engine::Reply;
use desen_frame::{Frame, Load, LoadFailure, LoadResult, Message, MessageBody};
use desen_shell::host::{Core, Host};
use desen_shell::raster::Raster;
use desen_shell_macos::args::{self, Command};
use desen_shell_macos::runtime::load::{Archives, Source};
use desen_shell_macos::runtime::session::Session;
use desen_shell_macos::runtime::storage::DataDir;

static NEXT: AtomicU64 = AtomicU64::new(1);
struct Folder(PathBuf);
impl Folder {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "desen-native-bindings-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Picky(Rc<RefCell<Vec<Load>>>);
impl Core for Picky {
    fn send(&mut self, message: Message) -> Reply {
        let MessageBody::Load(load) = message.body else { return Reply::None };
        let ok = load.archive.starts_with(b"good");
        self.0.borrow_mut().push(load);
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

fn host() -> (Host, Rc<RefCell<Vec<Load>>>) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    (Host::new(Box::new(Picky(seen.clone())), Box::new(NoRaster), Box::new(NoRaster)), seen)
}

#[allow(
    dead_code,
    reason = "The archived-base proof resolves this facade; current Session's inherent constructor takes precedence."
)]
trait LegacySession {
    fn with_host_with_bindings(
        host: Host,
        t: f64,
        archives: Archives,
        data: DataDir,
        bindings: Option<Vec<u8>>,
    ) -> Self;
}
impl LegacySession for Session {
    fn with_host_with_bindings(
        host: Host,
        t: f64,
        archives: Archives,
        data: DataDir,
        _bindings: Option<Vec<u8>>,
    ) -> Self {
        println!(
            "BASE ADAPTER: delegates to the actual old Session::with_host; no binding producer is added"
        );
        Self::with_host(host, t, archives, data)
    }
}

#[test]
fn explicit_bindings_flag_preserves_the_path_and_rejects_duplicates() {
    let parsed =
        args::parse(["--archive", "design.dsnpkg", "--bindings", "API bindings.json"].map(OsString::from));
    assert!(parsed.is_ok(), "the native CLI accepts the explicit app bindings file: {parsed:?}");
    let Command::Run(options) = parsed.unwrap() else { panic!("run expected") };
    assert!(format!("{options:?}").contains("bindings: Some(\"API bindings.json\")"));
    assert!(args::parse(["--bindings", "one.json", "--bindings", "two.json"].map(OsString::from)).is_err());
}

#[cfg(target_os = "macos")]
#[test]
fn an_explicit_unreadable_binding_file_stops_before_a_window_opens() {
    let folder = Folder::new();
    let missing = folder.0.join("missing-bindings.json");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_desen-shell-macos"))
        .arg("--bindings")
        .arg(&missing)
        .arg("--data")
        .arg(&folder.0)
        .output()
        .unwrap();
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(
        error.contains(&format!("cannot read {}:", missing.display())),
        "explicit IO failure is reported instead of starting with None: {error}"
    );
    assert!(!folder.0.join("last-good.dsnpkg").exists());
}

#[test]
fn all_fallback_archive_candidates_keep_the_current_app_bindings() {
    let folder = Folder::new();
    let data = DataDir::new(folder.0.join("data"));
    std::fs::create_dir_all(data.root()).unwrap();
    std::fs::write(data.last_good(), b"bad-cache").unwrap();
    let bundled = folder.0.join("app.dsnpkg");
    std::fs::write(&bundled, b"good-bundle").unwrap();
    let bindings = b"{ exact app bytes, not parsed by the shell }\0".to_vec();
    let (host, seen) = host();
    let mut session = Session::with_host_with_bindings(
        host,
        1.0,
        Archives { given: Some(b"bad-given".to_vec()), bundled: Some(bundled) },
        data.clone(),
        Some(bindings.clone()),
    );
    assert_eq!(session.source(), Some(Source::Bundled));
    let seen = seen.borrow();
    assert_eq!(
        seen.iter().map(|load| load.archive.as_slice()).collect::<Vec<_>>(),
        [b"bad-given".as_slice(), b"bad-cache".as_slice(), b"good-bundle".as_slice()]
    );
    assert!(
        seen.iter().all(|load| load.bindings.as_deref() == Some(bindings.as_slice())),
        "the same current app connection accompanies given, last-good and bundle: {seen:?}"
    );
    assert_eq!(std::fs::read(data.last_good()).unwrap(), b"good-bundle");
    assert_eq!(session.take_problems().len(), 2, "only the two failed designs are problems");
}

#[test]
fn empty_explicit_binding_bytes_stay_present_and_legacy_wrappers_stay_absent() {
    let folder = Folder::new();
    let (supplied, seen) = host();
    let session = Session::with_host_with_bindings(
        supplied,
        1.0,
        Archives { given: Some(b"good-current".to_vec()), bundled: None },
        DataDir::new(folder.0.join("explicit")),
        Some(Vec::new()),
    );
    assert_eq!(session.source(), Some(Source::Given));
    assert_eq!(
        seen.borrow()[0].bindings,
        Some(Vec::new()),
        "an empty file is present; only the adapter decides its validity"
    );
    let (legacy, seen) = host();
    let session = Session::with_host(
        legacy,
        1.0,
        Archives { given: Some(b"good-playground".to_vec()), bundled: None },
        DataDir::new(folder.0.join("legacy")),
    );
    assert_eq!(session.source(), Some(Source::Given));
    assert_eq!(seen.borrow()[0].bindings, None);
}

#[test]
fn the_last_good_candidate_receives_current_app_bytes_without_a_sidecar() {
    let folder = Folder::new();
    let data = DataDir::new(folder.0.join("data"));
    std::fs::create_dir_all(data.root()).unwrap();
    std::fs::write(data.last_good(), b"good-previous-design").unwrap();
    let bindings = b"current backend".to_vec();
    let (host, seen) = host();
    let session = Session::with_host_with_bindings(
        host,
        1.0,
        Archives { given: Some(b"bad-new-design".to_vec()), bundled: None },
        data,
        Some(bindings.clone()),
    );
    assert_eq!(session.source(), Some(Source::LastGood));
    assert_eq!(seen.borrow()[1].bindings, Some(bindings));
}
