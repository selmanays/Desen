//! `desen check` and `desen fmt` (spec 09 §11): the package folder, its
//! files, the text and JSON diagnostic formats and the exit codes.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use desen_core::base::archive::{FolderError, read_folder};
use desen_core::check::{check_runtime_folder, diagnostic_json};
use desen_core::diag::{Diagnostic, Severity, sort_and_dedup};
use desen_core::syntax::document::FileKind;
use desen_core::syntax::{format_file, not_regular_entry, parse_file};

pub const CHECK_USAGE: &str = "desen check [--package <dir>] [--bindings <file>] [--format text|json] [dir]";
pub const FMT_USAGE: &str = "desen fmt [--package <dir>] [dir]";

/// How a command ended (09 §11 item 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    Ok,
    /// An error diagnostic or a file `fmt` could not write.
    Failed,
    Usage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Text,
    Json,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub package: Option<PathBuf>,
    pub bindings: Option<PathBuf>,
    pub format: Format,
}

/// Parses the arguments after `check` or `fmt`.
pub fn parse_args(args: &[String], allow_format: bool) -> Result<Options, String> {
    let mut package = None;
    let mut bindings = None;
    let mut format = Format::Text;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--package" => {
                let dir = rest.next().ok_or("--package needs a folder")?;
                if package.replace(PathBuf::from(dir)).is_some() {
                    return Err("more than one package folder".into());
                }
            }
            "--format" if allow_format => {
                format = match rest.next().map(String::as_str) {
                    Some("text") => Format::Text,
                    Some("json") => Format::Json,
                    Some(other) => return Err(format!("unknown format `{other}`")),
                    None => return Err("--format needs `text` or `json`".into()),
                };
            }
            "--bindings" if allow_format => {
                let file =
                    rest.next().filter(|value| !value.starts_with('-')).ok_or("--bindings needs a file")?;
                if bindings.replace(PathBuf::from(file)).is_some() {
                    return Err("more than one bindings file".into());
                }
            }
            other if other.starts_with('-') => return Err(format!("unknown option `{other}`")),
            dir => {
                if package.replace(PathBuf::from(dir)).is_some() {
                    return Err("more than one package folder".into());
                }
            }
        }
    }
    Ok(Options { package, bindings, format })
}

/// The package folder: the one given, else the current folder when it holds
/// `package.dsn`, else `desen.package`, else the one pulled package under
/// `desen/<owner>/<name>/desen.package` (09 §11 item 2). Legacy
/// `desen/*.desen` folders remain readable.
pub fn package_folder(given: Option<&Path>, cwd: &Path) -> Result<PathBuf, String> {
    if let Some(dir) = given {
        return Ok(dir.to_path_buf());
    }
    if cwd.join("package.dsn").is_file() {
        return Ok(cwd.to_path_buf());
    }
    let canonical = cwd.join("desen.package");
    if canonical.is_dir() {
        return Ok(canonical);
    }
    let mut found = Vec::new();
    if let Ok(entries) = fs::read_dir(cwd.join("desen")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && path.extension().is_some_and(|e| e == "desen") {
                found.push(path);
            } else if path.is_dir()
                && let Ok(packages) = fs::read_dir(path)
            {
                for package in packages.flatten() {
                    let path = package.path().join("desen.package");
                    if path.is_dir() {
                        found.push(path);
                    }
                }
            }
        }
    }
    found.sort();
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err("no package here: give a folder, or run in a folder with `package.dsn`".into()),
        _ => Err("more than one package under `desen/`; give one with --package".into()),
    }
}

/// A package's files as the core reads them: `/`-separated relative path
/// and bytes.
pub type Files = Vec<(String, Vec<u8>)>;

/// The package's regular files, with `/`-separated relative paths, sorted,
/// and its entries that are not regular files (`read_folder`: hidden
/// entries are skipped and symbolic links are never followed).
pub fn read_files(root: &Path) -> Result<(Files, Vec<String>), FolderError> {
    let folder = read_folder(root)?;
    let files = folder.files.into_iter().map(|entry| (entry.path, entry.bytes)).collect();
    Ok((files, folder.not_regular))
}

fn read_bindings(path: &Path) -> io::Result<Vec<u8>> {
    use std::io::Read;
    if !fs::symlink_metadata(path)?.file_type().is_file() {
        return Err(io::Error::other("bindings must be a regular file"));
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        #[cfg(target_os = "macos")]
        options.custom_flags(0x100 | 0x4);
        #[cfg(target_os = "linux")]
        options.custom_flags(0x20000 | 0x800);
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > 16 * 1024 * 1024 {
        return Err(io::Error::other("bindings must be a regular file within 16 MiB"));
    }
    let mut bytes = Vec::new();
    file.take(16 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > 16 * 1024 * 1024 {
        return Err(io::Error::other("bindings exceed 16 MiB"));
    }
    Ok(bytes)
}

/// Overwrites `path` only while it is still a regular file, so a symbolic
/// link put in its place after the package was read is never written
/// through.
fn write_regular(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if !fs::symlink_metadata(path)?.file_type().is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    let mut options = fs::OpenOptions::new();
    options.write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        #[cfg(target_os = "macos")]
        options.custom_flags(0x100 | 0x4);
        #[cfg(target_os = "linux")]
        options.custom_flags(0x20000 | 0x800);
    }
    let mut file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    file.set_len(0)?;
    file.write_all(bytes)
}

/// One diagnostic in the text format: `<path>:<line>:<col>: <E|W> <code> <message>`.
pub fn text_line(d: &Diagnostic, prefix: &str) -> String {
    let path = match (prefix.is_empty(), d.file.is_empty()) {
        (_, true) => prefix.trim_end_matches('/').to_string(),
        (true, false) => d.file.clone(),
        (false, false) => format!("{prefix}{}", d.file),
    };
    let severity = match d.severity {
        Severity::Error => "E",
        Severity::Warning => "W",
    };
    match d.location {
        Some(l) => format!("{path}:{}:{}: {severity} {} {}", l.line, l.column, d.code, d.message),
        None => format!("{path}: {severity} {} {}", d.code, d.message),
    }
}

/// The folder as the text format prints it: relative to the current
/// folder, ending with `/`, or empty for the current folder itself.
fn display_prefix(folder: &Path, cwd: &Path) -> String {
    let relative = folder.strip_prefix(cwd).unwrap_or(folder);
    let text = relative.to_string_lossy().replace('\\', "/");
    if text.is_empty() || text == "." { String::new() } else { format!("{}/", text.trim_end_matches('/')) }
}

/// `desen check`: returns the output and the exit. Besides the check's
/// diagnostics it reports each use of a construct this CLI's engine build
/// does not implement, the R7403s a load would refuse the package with
/// (09 §7.3 item 5, §11).
pub fn check(options: &Options, cwd: &Path) -> (String, Exit) {
    let folder = match package_folder(options.package.as_deref(), cwd) {
        Ok(folder) => folder,
        Err(message) => return (format!("desen check: {message}\n"), Exit::Usage),
    };
    let (files, not_regular) = match read_files(&folder) {
        Ok(read) => read,
        Err(e) => return (format!("desen check: cannot read {}: {e}\n", folder.display()), Exit::Usage),
    };
    let (package, mut diagnostics) = check_runtime_folder(&files, &not_regular);
    if let Some(package) = &package {
        if let Some(path) = &options.bindings {
            let path = if path.is_absolute() { path.clone() } else { cwd.join(path) };
            let bytes = match read_bindings(&path) {
                Ok(bytes) => bytes,
                Err(error) => return (format!("desen check: cannot read bindings: {error}\n"), Exit::Usage),
            };
            diagnostics.extend(desen_core::binding::deploy_check(&bytes, package));
        }
        sort_and_dedup(&mut diagnostics);
    }
    let exit = if diagnostics.iter().any(Diagnostic::is_error) { Exit::Failed } else { Exit::Ok };
    let output = match options.format {
        Format::Text => {
            let prefix = display_prefix(&folder, cwd);
            diagnostics.iter().map(|d| text_line(d, &prefix) + "\n").collect()
        }
        Format::Json => {
            let list = desen_core::base::json::Json::Array(diagnostics.iter().map(diagnostic_json).collect());
            list.to_text() + "\n"
        }
    };
    (output, exit)
}

/// The `.dsn` files `fmt` rewrites: every recognized file that is not
/// vendored, embedded or hidden.
fn formattable(path: &str) -> bool {
    path.ends_with(".dsn")
        && !path.split('/').any(|p| p.starts_with('.'))
        && !["packages/", "embedded/", "assets/"].iter().any(|p| path.starts_with(p))
        && FileKind::of_path(path).is_some()
}

/// `desen fmt`: rewrites each file to its canonical text; a file that does
/// not parse, or has no normal form, is left as it is.
pub fn fmt(options: &Options, cwd: &Path) -> (String, Exit) {
    let folder = match package_folder(options.package.as_deref(), cwd) {
        Ok(folder) => folder,
        Err(message) => return (format!("desen fmt: {message}\n"), Exit::Usage),
    };
    let (files, not_regular) = match read_files(&folder) {
        Ok(read) => read,
        Err(e) => return (format!("desen fmt: cannot read {}: {e}\n", folder.display()), Exit::Usage),
    };
    let prefix = display_prefix(&folder, cwd);
    let mut output = String::new();
    let mut exit = Exit::Ok;
    for path in &not_regular {
        output.push_str(&text_line(&not_regular_entry(path), &prefix));
        output.push('\n');
        exit = Exit::Failed;
    }
    for (path, bytes) in files.iter().filter(|(p, _)| formattable(p)) {
        let (file, diagnostics) = parse_file(path, bytes);
        let Some(file) = file else {
            for d in &diagnostics {
                output.push_str(&text_line(d, &prefix));
                output.push('\n');
            }
            exit = Exit::Failed;
            continue;
        };
        let Some(text) = format_file(&file) else {
            output.push_str(&format!(
                "{prefix}{path}: E D6204 The file holds a node that has no canonical text.\n"
            ));
            exit = Exit::Failed;
            continue;
        };
        if text.as_bytes() != bytes.as_slice() {
            if let Err(e) = write_regular(&folder.join(path), text.as_bytes()) {
                output.push_str(&format!("desen fmt: cannot write {prefix}{path}: {e}\n"));
                exit = Exit::Failed;
                continue;
            }
            output.push_str(&format!("{prefix}{path}\n"));
        }
    }
    (output, exit)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("desen-cli-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("pages")).unwrap();
        dir
    }

    const MANIFEST: &str =
        "desen 1\n\npackage acme/test\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";

    #[test]
    fn parses_arguments() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let o = parse_args(&args(&["--format", "json", "pkg"]), true).unwrap();
        assert_eq!(o.format, Format::Json);
        assert_eq!(o.package, Some(PathBuf::from("pkg")));
        assert!(parse_args(&args(&["--format", "json"]), false).is_err());
        assert!(parse_args(&args(&["a", "b"]), true).is_err());
        assert_eq!(parse_args(&args(&["--bindings", "x"]), true).unwrap().bindings, Some(PathBuf::from("x")));
        assert!(parse_args(&args(&["--bindings", "x"]), false).is_err());
    }

    #[test]
    fn checks_a_package_and_sets_the_exit() {
        let dir = scratch("check");
        fs::write(dir.join("package.dsn"), MANIFEST).unwrap();
        fs::write(
            dir.join("pages/home.dsn"),
            "page home\n\nthing home\n  structure.screen: true\n  geometry.size.width: \"wide\"\n",
        )
        .unwrap();
        let options = Options { package: Some(dir.clone()), bindings: None, format: Format::Text };
        let (out, exit) = check(&options, &dir);
        assert_eq!(exit, Exit::Failed);
        assert_eq!(out, "pages/home.dsn:4:24: E D2406 Expected `(length | fit)?`, found `text`.\n");
        fs::write(
            dir.join("pages/home.dsn"),
            "page home\n\nthing home\n  structure.screen: true\n  geometry.size.width: 12\n",
        )
        .unwrap();
        let (out, exit) = check(&options, &dir);
        assert_eq!((out.as_str(), exit), ("", Exit::Ok));
        let json = Options { format: Format::Json, ..options };
        fs::write(
            dir.join("pages/home.dsn"),
            "page home\n\nthing home\n  structure.screen: true\n  geometry.sizes: 1\n",
        )
        .unwrap();
        let (out, exit) = check(&json, &dir);
        assert_eq!(exit, Exit::Failed);
        assert!(out.starts_with("[{\"code\":\"D2102\",\"severity\":\"error\""), "{out}");
        let _ = fs::remove_dir_all(&dir);
    }

    /// 09 §11: `check` reports each use of a construct this engine build
    /// does not implement as a located R7403 error, in order with the
    /// check's own diagnostics, with or without check errors.
    #[test]
    fn reports_what_this_engine_build_does_not_implement() {
        let dir = scratch("unimplemented");
        fs::write(dir.join("package.dsn"), MANIFEST).unwrap();
        let home = concat!(
            "page home\n\nthing home\n",
            "  geometry.size.width: 12\n",
            "  content.text.value: upper($a)\n",
            "  interaction.pointer.click: [\n",
            "    set $a = lower($a),\n",
            "    navigate home,\n",
            "  ]\n",
            "  state.local: { $a = \"a\" }\n",
            "  structure.screen: true\n",
        );
        fs::write(dir.join("pages/home.dsn"), home).unwrap();
        let options = Options { package: Some(dir.clone()), bindings: None, format: Format::Text };
        let press = "pages/home.dsn:3:7: W D5006 `home` reacts to a press but no keyboard can reach it; \
                     make it focusable or give it an interactive role.\n";
        let upper =
            "pages/home.dsn:5:23: E R7403 The function `upper` is not implemented by this engine build.\n";
        let lower =
            "pages/home.dsn:7:14: E R7403 The function `lower` is not implemented by this engine build.\n";
        let (out, exit) = check(&options, &dir);
        assert_eq!(exit, Exit::Failed);
        assert_eq!(out, format!("{press}{upper}{lower}"));
        // A check error comes in its place among them.
        fs::write(dir.join("pages/home.dsn"), home.replace("12", "\"wide\"")).unwrap();
        let (out, exit) = check(&options, &dir);
        assert_eq!(exit, Exit::Failed);
        let wide = "pages/home.dsn:4:24: E D2406 Expected `(length | fit)?`, found `text`.\n";
        assert_eq!(out, format!("{press}{wide}{upper}{lower}"));
        let json = Options { format: Format::Json, ..options.clone() };
        let (out, _) = check(&json, &dir);
        assert_eq!(out.matches("\"code\":\"R7403\"").count(), 2, "{out}");
        // Without them the package checks clean.
        fs::write(
            dir.join("pages/home.dsn"),
            "page home\n\nthing home\n  structure.screen: true\n  content.text.value: trim(\" a \")\n",
        )
        .unwrap();
        assert_eq!(check(&options, &dir), (String::new(), Exit::Ok));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn finds_the_package_folder() {
        let dir = scratch("folder");
        assert!(package_folder(None, &dir).is_err());
        fs::create_dir_all(dir.join("desen/app.desen")).unwrap();
        assert_eq!(package_folder(None, &dir).unwrap(), dir.join("desen/app.desen"));
        fs::create_dir_all(dir.join("desen/other.desen")).unwrap();
        assert!(package_folder(None, &dir).is_err());
        fs::write(dir.join("package.dsn"), MANIFEST).unwrap();
        assert_eq!(package_folder(None, &dir).unwrap(), dir);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn finds_canonical_packages_without_using_the_manifest_name_as_the_folder_name() {
        let dir = scratch("canonical-folder");
        let pulled = dir.join("desen/acme/design/desen.package");
        fs::create_dir_all(&pulled).unwrap();
        assert_eq!(package_folder(None, &dir).unwrap(), pulled);
        assert_eq!(package_folder(None, pulled.parent().unwrap()).unwrap(), pulled);
        let legacy = dir.join("desen/previous.desen");
        fs::create_dir_all(&legacy).unwrap();
        assert!(package_folder(None, &dir).is_err(), "canonical and legacy candidates are ambiguous");
        fs::remove_dir_all(legacy).unwrap();
        fs::create_dir_all(dir.join("desen/other/design/desen.package")).unwrap();
        assert!(package_folder(None, &dir).is_err(), "identities from different owners are ambiguous");
        assert_eq!(package_folder(Some(&pulled), &dir).unwrap(), pulled);
        let canonical = dir.join("desen.package");
        fs::create_dir_all(&canonical).unwrap();
        assert_eq!(package_folder(None, &dir).unwrap(), canonical);
        fs::write(dir.join("package.dsn"), MANIFEST).unwrap();
        assert_eq!(package_folder(None, &dir).unwrap(), dir);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn formats_files_and_leaves_broken_ones() {
        let dir = scratch("fmt");
        fs::write(dir.join("package.dsn"), MANIFEST).unwrap();
        fs::write(
            dir.join("pages/home.dsn"),
            "page home\n\nthing home\n  structure.screen: true\n  content.text.value:   \"a\"\n  geometry.size: 1\n",
        )
        .unwrap();
        fs::write(
            dir.join("pages/broken.dsn"),
            "page broken\n\nthing broken\n  structure.screen: true\n  geometry.size: (\n",
        )
        .unwrap();
        let options = Options { package: Some(dir.clone()), bindings: None, format: Format::Text };
        let (out, exit) = fmt(&options, &dir);
        assert_eq!(exit, Exit::Failed);
        assert!(out.contains("pages/home.dsn\n"), "{out}");
        assert!(out.contains("pages/broken.dsn:"), "{out}");
        let home = fs::read_to_string(dir.join("pages/home.dsn")).unwrap();
        assert_eq!(
            home,
            "page home\n\nthing home\n  geometry.size: 1\n  content.text.value: \"a\"\n  structure.screen: true\n"
        );
        let broken = fs::read_to_string(dir.join("pages/broken.dsn")).unwrap();
        assert_eq!(broken, "page broken\n\nthing broken\n  structure.screen: true\n  geometry.size: (\n");
        fs::remove_file(dir.join("pages/broken.dsn")).unwrap();
        let (out, exit) = fmt(&options, &dir);
        assert_eq!((out.as_str(), exit), ("", Exit::Ok));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ignores_hidden_entries() {
        let dir = scratch("hidden");
        fs::write(dir.join("package.dsn"), MANIFEST).unwrap();
        fs::write(dir.join("pages/home.dsn"), "page home\n\nthing home\n  structure.screen: true\n").unwrap();
        fs::create_dir_all(dir.join(".git")).unwrap();
        fs::write(dir.join(".git/HEAD"), "not a package file").unwrap();
        fs::write(dir.join("pages/.draft.dsn"), "thing   draft\n").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/nonexistent/desen", dir.join(".dangling")).unwrap();
        let options = Options { package: Some(dir.clone()), bindings: None, format: Format::Text };
        assert_eq!(check(&options, &dir), (String::new(), Exit::Ok));
        assert_eq!(fmt(&options, &dir), (String::new(), Exit::Ok));
        assert_eq!(fs::read_to_string(dir.join("pages/.draft.dsn")).unwrap(), "thing   draft\n");
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn reports_symbolic_links_and_never_writes_through_them() {
        let dir = scratch("symlink");
        let outside = dir.with_file_name(format!("desen-cli-symlink-outside-{}", std::process::id()));
        let _ = fs::remove_dir_all(&outside);
        fs::create_dir_all(&outside).unwrap();
        fs::write(
            outside.join("home.dsn"),
            "page home\n\nthing home\n  structure.screen: true\n  geometry.size.width:    12\n",
        )
        .unwrap();
        fs::write(dir.join("package.dsn"), MANIFEST).unwrap();
        std::os::unix::fs::symlink(outside.join("home.dsn"), dir.join("pages/home.dsn")).unwrap();
        let options = Options { package: Some(dir.clone()), bindings: None, format: Format::Text };
        // The link is D6001, and the entry `home` it would declare is not
        // also reported missing (10 §2.5 item 4).
        let (out, exit) = check(&options, &dir);
        assert_eq!(exit, Exit::Failed);
        assert_eq!(out, "pages/home.dsn: E D6001 `pages/home.dsn` is not a regular file.\n");
        let (out, exit) = fmt(&options, &dir);
        assert_eq!(exit, Exit::Failed);
        assert_eq!(out, "pages/home.dsn: E D6001 `pages/home.dsn` is not a regular file.\n");
        let outside_text = fs::read_to_string(outside.join("home.dsn")).unwrap();
        assert_eq!(
            outside_text,
            "page home\n\nthing home\n  structure.screen: true\n  geometry.size.width:    12\n"
        );
        // A linked folder is not followed either.
        fs::remove_file(dir.join("pages/home.dsn")).unwrap();
        fs::remove_dir(dir.join("pages")).unwrap();
        std::os::unix::fs::symlink(&outside, dir.join("pages")).unwrap();
        let (out, exit) = fmt(&options, &dir);
        assert_eq!(exit, Exit::Failed);
        assert_eq!(out, "pages: E D6001 `pages` is not a regular file.\n");
        let outside_text = fs::read_to_string(outside.join("home.dsn")).unwrap();
        assert_eq!(
            outside_text,
            "page home\n\nthing home\n  structure.screen: true\n  geometry.size.width:    12\n"
        );
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&outside);
    }
    #[test]
    fn check_accepts_a_real_vendored_runtime_library() {
        let dir = scratch("vendored-runtime-library");
        fs::create_dir_all(dir.join("packages/ui/templates")).unwrap();
        fs::write(dir.join("package.dsn"), format!("{MANIFEST}  uses\n    ui: \"acme/ui@0.1.0\"\n")).unwrap();
        fs::write(dir.join("pages/home.dsn"),"page home\n\nthing home\n  structure.screen: true\n\n  thing item\n    structure.instance: ui::badge\n").unwrap();
        fs::write(
            dir.join("packages/ui/package.dsn"),
            "desen 1\n\npackage acme/ui\n  version: \"0.1.0\"\n  engine: \"1.0\"\n",
        )
        .unwrap();
        fs::write(dir.join("packages/ui/templates/badge.dsn"), "thing badge\n  structure.template: true\n")
            .unwrap();
        let options = Options { package: Some(dir.clone()), bindings: None, format: Format::Text };
        let (output, exit) = check(&options, &dir);
        assert_eq!(exit, Exit::Ok, "{output}");
        fs::remove_dir_all(dir).unwrap();
    }
}
