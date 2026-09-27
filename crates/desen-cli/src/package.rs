//! `desen check` and `desen fmt` (spec 09 §11): the package folder, its
//! files, the text and JSON diagnostic formats and the exit codes.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use desen_core::check::{check_files, diagnostic_json};
use desen_core::diag::{Diagnostic, Severity};
use desen_core::syntax::document::FileKind;
use desen_core::syntax::{format_file, parse_file};

pub const CHECK_USAGE: &str = "desen check [--package <dir>] [--format text|json] [dir]";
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
    pub format: Format,
}

/// Parses the arguments after `check` or `fmt`.
pub fn parse_args(args: &[String], allow_format: bool) -> Result<Options, String> {
    let mut package = None;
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
            other if other.starts_with('-') => return Err(format!("unknown option `{other}`")),
            dir => {
                if package.replace(PathBuf::from(dir)).is_some() {
                    return Err("more than one package folder".into());
                }
            }
        }
    }
    Ok(Options { package, format })
}

/// The package folder: the one given, else the current folder when it holds
/// `package.dsn`, else the one `desen/*.desen` folder (09 §11 item 2).
pub fn package_folder(given: Option<&Path>, cwd: &Path) -> Result<PathBuf, String> {
    if let Some(dir) = given {
        return Ok(dir.to_path_buf());
    }
    if cwd.join("package.dsn").is_file() {
        return Ok(cwd.to_path_buf());
    }
    let mut found = Vec::new();
    if let Ok(entries) = fs::read_dir(cwd.join("desen")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && path.extension().is_some_and(|e| e == "desen") {
                found.push(path);
            }
        }
    }
    found.sort();
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => Err("no package here: give a folder, or run in a folder with `package.dsn`".into()),
        _ => Err("more than one `desen/*.desen` folder; give one with --package".into()),
    }
}

/// Every file of the package, with `/`-separated relative paths, sorted.
pub fn read_files(root: &Path) -> io::Result<Vec<(String, Vec<u8>)>> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir)? {
            let path = entry?.path();
            let Ok(relative) = path.strip_prefix(root) else { continue };
            let relative: Vec<String> =
                relative.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
            let relative = relative.join("/");
            if path.is_dir() {
                stack.push(path);
            } else {
                files.push((relative, fs::read(&path)?));
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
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

/// `desen check`: returns the output and the exit.
pub fn check(options: &Options, cwd: &Path) -> (String, Exit) {
    let folder = match package_folder(options.package.as_deref(), cwd) {
        Ok(folder) => folder,
        Err(message) => return (format!("desen check: {message}\n"), Exit::Usage),
    };
    let files = match read_files(&folder) {
        Ok(files) => files,
        Err(e) => return (format!("desen check: cannot read {}: {e}\n", folder.display()), Exit::Usage),
    };
    let (_, diagnostics) = check_files(&files);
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
    let files = match read_files(&folder) {
        Ok(files) => files,
        Err(e) => return (format!("desen fmt: cannot read {}: {e}\n", folder.display()), Exit::Usage),
    };
    let prefix = display_prefix(&folder, cwd);
    let mut output = String::new();
    let mut exit = Exit::Ok;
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
            if let Err(e) = fs::write(folder.join(path), text.as_bytes()) {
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
        fs::create_dir_all(dir.join("screens")).unwrap();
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
        assert!(parse_args(&args(&["--bindings", "x"]), true).is_err());
    }

    #[test]
    fn checks_a_package_and_sets_the_exit() {
        let dir = scratch("check");
        fs::write(dir.join("package.dsn"), MANIFEST).unwrap();
        fs::write(dir.join("screens/home.dsn"), "thing home\n  geometry.size.width: \"wide\"\n").unwrap();
        let options = Options { package: Some(dir.clone()), format: Format::Text };
        let (out, exit) = check(&options, &dir);
        assert_eq!(exit, Exit::Failed);
        assert_eq!(out, "screens/home.dsn:2:24: E D2406 Expected `(length | fill | fit)?`, found `text`.\n");
        fs::write(dir.join("screens/home.dsn"), "thing home\n  geometry.size.width: 12\n").unwrap();
        let (out, exit) = check(&options, &dir);
        assert_eq!((out.as_str(), exit), ("", Exit::Ok));
        let json = Options { format: Format::Json, ..options };
        fs::write(dir.join("screens/home.dsn"), "thing home\n  geometry.sizes: 1\n").unwrap();
        let (out, exit) = check(&json, &dir);
        assert_eq!(exit, Exit::Failed);
        assert!(out.starts_with("[{\"code\":\"D2102\",\"severity\":\"error\""), "{out}");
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
    fn formats_files_and_leaves_broken_ones() {
        let dir = scratch("fmt");
        fs::write(dir.join("package.dsn"), MANIFEST).unwrap();
        fs::write(
            dir.join("screens/home.dsn"),
            "thing home\n  content.text.value:   \"a\"\n  geometry.size: 1\n",
        )
        .unwrap();
        fs::write(dir.join("screens/broken.dsn"), "thing broken\n  geometry.size: (\n").unwrap();
        let options = Options { package: Some(dir.clone()), format: Format::Text };
        let (out, exit) = fmt(&options, &dir);
        assert_eq!(exit, Exit::Failed);
        assert!(out.contains("screens/home.dsn\n"), "{out}");
        assert!(out.contains("screens/broken.dsn:"), "{out}");
        let home = fs::read_to_string(dir.join("screens/home.dsn")).unwrap();
        assert_eq!(home, "thing home\n  geometry.size: 1\n  content.text.value: \"a\"\n");
        let broken = fs::read_to_string(dir.join("screens/broken.dsn")).unwrap();
        assert_eq!(broken, "thing broken\n  geometry.size: (\n");
        fs::remove_file(dir.join("screens/broken.dsn")).unwrap();
        let (out, exit) = fmt(&options, &dir);
        assert_eq!((out.as_str(), exit), ("", Exit::Ok));
        let _ = fs::remove_dir_all(&dir);
    }
}
