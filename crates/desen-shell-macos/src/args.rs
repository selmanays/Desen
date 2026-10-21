//! The command line.
//!
//! ```text
//! desen-shell-macos [--package <dir> | --archive <file>] [--data <dir>]
//!                   [--size <width>x<height>] [--smoke [quit] [--seed <u64>]]
//! ```

#![forbid(unsafe_code)]

use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

pub const USAGE: &str = "\
usage: desen-shell-macos [--package <dir> | --archive <file>] [--data <dir>]
                         [--size <width>x<height>] [--smoke [quit] [--seed <u64>]]

  --package <dir>    run a package folder (archived on start)
  --archive <file>   run a package archive (.dsnpkg)
  --bindings <file>  developer binding map for the running package
  --data <dir>       the data folder (default: ~/Library/Application Support/<app>)
  --size WxH         the window's content size in points (default: the usable
                     area of the screen it opens on, or the size the package's
                     window had last time)
  --smoke [quit]     development window checks (requires app-tests feature);
                     end without taking focus; `quit` ends through the app's
                     Quit instead of closing the window
  --seed <u64>       the launch seed of a smoke run (a normal run draws one)";

/// The largest content side accepted, in points.
const MAX_SIDE: f64 = 16384.0;

/// What the app runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceArg {
    Package(PathBuf),
    Archive(PathBuf),
}

impl SourceArg {
    pub fn path(&self) -> &std::path::Path {
        match self {
            SourceArg::Package(path) | SourceArg::Archive(path) => path,
        }
    }

    /// The archive bytes: a package folder is archived (09 §7.1).
    pub fn archive(&self) -> Result<Vec<u8>, String> {
        match self {
            SourceArg::Package(dir) => desen_core::base::archive::archive_folder(dir)
                .map(|archive| archive.to_bytes())
                .map_err(|e| format!("cannot archive {}: {e}", dir.display())),
            SourceArg::Archive(file) => {
                std::fs::read(file).map_err(|e| format!("cannot read {}: {e}", file.display()))
            }
        }
    }
}

/// How a smoke run ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmokeEnd {
    /// The window closes; `run` returns and the app exits.
    Close,
    /// The app's Quit (`terminate:`).
    Quit,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Options {
    pub source: Option<SourceArg>,
    /// An app package (`<Name>.desen`) this runner opens as its own app.
    pub app: Option<PathBuf>,
    pub data: Option<PathBuf>,
    pub bindings: Option<PathBuf>,
    /// The content size in points, when given.
    pub size: Option<(f64, f64)>,
    pub smoke: Option<SmokeEnd>,
    /// Only with `--smoke`: runs are reproducible only there (09 §4.3).
    pub seed: Option<u64>,
}

impl Options {
    /// Whether the app takes focus: a normal run activates the app and
    /// makes its window key; a smoke run never does, so it never takes
    /// focus from the user. The launch environment says the window is
    /// focused exactly then.
    pub fn takes_focus(&self) -> bool {
        self.smoke.is_none()
    }

    /// Whether the app runs its bundled archive — the bundle's, or an
    /// opened app package's — which may check for its release (09 §7.4):
    /// no `--package` or `--archive` is given. One that is given and cannot
    /// be read is still a development run.
    pub fn runs_bundled(&self) -> bool {
        self.source.is_none()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Run(Options),
    Help,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgError(pub String);

impl fmt::Display for ArgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Parses the arguments after the program name.
pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Command, ArgError> {
    let mut options = Options::default();
    let mut args = args.into_iter().peekable();
    while let Some(arg) = args.next() {
        let flag = arg.to_str().ok_or_else(|| ArgError(format!("unknown argument {arg:?}")))?;
        let mut value = |name: &str| args.next().ok_or_else(|| ArgError(format!("{name} needs a value")));
        match flag {
            "--help" | "-h" => return Ok(Command::Help),
            "--package" | "--archive" => {
                if options.source.is_some() {
                    return Err(ArgError("give one of --package and --archive, once".into()));
                }
                let path = PathBuf::from(value(flag)?);
                options.source = Some(if flag == "--package" {
                    SourceArg::Package(path)
                } else {
                    SourceArg::Archive(path)
                });
            }
            "--bindings" => {
                once(&options.bindings, flag)?;
                options.bindings = Some(PathBuf::from(value(flag)?));
            }
            "--app" => {
                once(&options.app, flag)?;
                options.app = Some(PathBuf::from(value(flag)?));
            }
            "--data" => {
                once(&options.data, flag)?;
                options.data = Some(PathBuf::from(value(flag)?));
            }
            "--size" => {
                once(&options.size, flag)?;
                options.size = Some(parse_size(&value(flag)?)?);
            }
            "--seed" => {
                once(&options.seed, flag)?;
                let text = value(flag)?;
                let seed = text.to_str().and_then(|t| t.parse::<u64>().ok());
                options.seed =
                    Some(seed.ok_or_else(|| ArgError(format!("--seed takes a u64, not {text:?}")))?);
            }
            "--smoke" => {
                if !cfg!(any(feature = "app-tests", test)) {
                    return Err(ArgError("--smoke requires the app-tests feature".into()));
                }
                once(&options.smoke, flag)?;
                let quit = args.peek().is_some_and(|next| next == "quit");
                if quit {
                    args.next();
                }
                options.smoke = Some(if quit { SmokeEnd::Quit } else { SmokeEnd::Close });
            }
            _ => return Err(ArgError(format!("unknown argument {flag}"))),
        }
    }
    // An app package is its own app: its archive, bindings and registry.
    if options.app.is_some() && (options.source.is_some() || options.bindings.is_some()) {
        return Err(ArgError(
            "--app opens a package as its own app: give no --package, --archive or --bindings".into(),
        ));
    }
    if options.seed.is_some() && options.smoke.is_none() {
        return Err(ArgError("--seed is only for --smoke; a normal launch draws a fresh seed".into()));
    }
    // A smoke run's checks are laid out for one window; without --size the
    // window would take the screen's size.
    if options.smoke.is_some() && options.size.is_none() {
        return Err(ArgError("--smoke needs --size: its checks are laid out for one window size".into()));
    }
    Ok(Command::Run(options))
}

fn once<T>(slot: &Option<T>, flag: &str) -> Result<(), ArgError> {
    if slot.is_some() { Err(ArgError(format!("{flag} is given twice"))) } else { Ok(()) }
}

fn parse_size(text: &OsString) -> Result<(f64, f64), ArgError> {
    let fail = || ArgError(format!("--size takes <width>x<height> in points, not {text:?}"));
    let text = text.to_str().ok_or_else(fail)?;
    let (w, h) = text.split_once('x').ok_or_else(fail)?;
    let side = |s: &str| s.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 1.0 && *v <= MAX_SIDE);
    Ok((side(w).ok_or_else(fail)?, side(h).ok_or_else(fail)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> Result<Options, ArgError> {
        match parse(args.iter().map(OsString::from))? {
            Command::Run(options) => Ok(options),
            Command::Help => Err(ArgError("help".into())),
        }
    }

    #[test]
    fn defaults() {
        assert_eq!(run(&[]).unwrap(), Options::default());
        assert_eq!(Options::default().size, None);
        assert_eq!(parse([OsString::from("--help")]).unwrap(), Command::Help);
    }

    #[test]
    fn every_flag() {
        let options =
            run(&["--package", "app/project/desen.package", "--data", "/tmp/d", "--size", "900x560.5"])
                .unwrap();
        assert_eq!(options.source, Some(SourceArg::Package("app/project/desen.package".into())));
        assert_eq!(options.data, Some(PathBuf::from("/tmp/d")));
        assert_eq!(options.size, Some((900.0, 560.5)));
        assert_eq!(options.smoke, None);
        let options =
            run(&["--archive", "a.dsnpkg", "--smoke", "--seed", "42", "--size", "1280x800"]).unwrap();
        assert_eq!(options.source, Some(SourceArg::Archive("a.dsnpkg".into())));
        assert_eq!((options.smoke, options.seed), (Some(SmokeEnd::Close), Some(42)));
        let options = run(&["--smoke", "quit", "--seed", "7", "--size", "1280x800"]).unwrap();
        assert_eq!((options.smoke, options.seed), (Some(SmokeEnd::Quit), Some(7)));
        assert_eq!(options.source.map(|s| s.path().to_path_buf()), None);
    }

    #[test]
    fn bindings_are_an_explicit_developer_file() {
        assert_eq!(
            run(&["--bindings", "desen/bindings.json"]).unwrap().bindings,
            Some(PathBuf::from("desen/bindings.json"))
        );
        assert!(run(&["--bindings"]).is_err());
        assert!(run(&["--bindings", "a", "--bindings", "b"]).is_err());
    }

    #[test]
    fn only_a_normal_run_takes_focus() {
        assert!(run(&[]).unwrap().takes_focus());
        assert!(run(&["--package", "p.desen", "--size", "900x560"]).unwrap().takes_focus());
        assert!(!run(&["--smoke", "--size", "1280x800"]).unwrap().takes_focus());
        assert!(!run(&["--smoke", "quit", "--seed", "7", "--size", "1280x800"]).unwrap().takes_focus());
    }

    #[test]
    fn a_smoke_run_needs_a_size() {
        assert!(run(&["--package", "p.desen", "--smoke"]).is_err());
        assert!(run(&["--package", "p.desen", "--smoke", "--size", "1280x800"]).is_ok());
    }

    #[test]
    fn mistakes_are_errors() {
        for args in [
            &["--seed", "1"][..],
            &["--package", "a", "--archive", "b"],
            &["--package", "a", "--package", "b"],
            &["--size", "0x10"],
            &["--size", "100"],
            &["--size", "100x-1"],
            &["--size", "1e9x10"],
            &["--smoke", "--seed", "x"],
            &["--smoke", "--smoke"],
            &["--data"],
            &["--frobnicate"],
            &["quit"],
        ] {
            assert!(run(args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn a_missing_package_is_a_readable_error() {
        let missing = SourceArg::Package(std::env::temp_dir().join("desen-no-such-package.desen"));
        assert!(missing.archive().unwrap_err().starts_with("cannot archive"));
        let missing = SourceArg::Archive(std::env::temp_dir().join("desen-no-such-archive.dsnpkg"));
        assert!(missing.archive().unwrap_err().starts_with("cannot read"));
    }

    #[test]
    fn an_app_package_is_opened_alone_as_its_own_app() {
        let opened = run(&["--app", "Notes.desen", "--data", "/tmp/d"]).unwrap();
        assert_eq!(opened.app, Some(PathBuf::from("Notes.desen")));
        assert!(opened.runs_bundled(), "an opened package checks for its release");
        for args in [
            &["--app", "Notes.desen", "--archive", "a.dsnpkg"][..],
            &["--package", "p", "--app", "Notes.desen"],
            &["--app", "Notes.desen", "--bindings", "b.json"],
            &["--app", "A.desen", "--app", "B.desen"],
            &["--app"],
        ] {
            assert!(run(args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn a_given_source_that_cannot_be_read_is_still_no_bundled_run() {
        let args = |list: &[&str]| list.iter().map(OsString::from).collect::<Vec<_>>();
        let Ok(Command::Run(plain)) = parse(args(&[])) else { panic!("a plain run") };
        assert!(plain.runs_bundled());
        let missing = std::env::temp_dir().join("desen-no-such-package.desen");
        let missing = missing.to_str().unwrap();
        for flag in ["--package", "--archive"] {
            let Ok(Command::Run(given)) = parse(args(&[flag, missing])) else { panic!("{flag}") };
            assert!(given.source.as_ref().is_some_and(|s| s.archive().is_err()), "{flag}: unreadable");
            assert!(!given.runs_bundled(), "{flag}: a development run never checks for a release");
        }
    }
}
