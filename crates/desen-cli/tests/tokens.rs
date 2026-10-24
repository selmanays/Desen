//! `desen tokens export` and `desen tokens import` (09 §11) as processes
//! of the real CLI: a package's collections exported to a DTCG file
//! outside it, then imported into another package, give the same
//! variables file. Each test works in a folder of its own under the
//! temporary directory and removes only that folder.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

const MANIFEST: &str =
    "desen 1\n\npackage acme/tokens\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";
const HOME: &str = "page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n";
const SPACE: &str = "variables space: length\n  description \"Spacing\"\n  sm: 4\n  md: 8\n";

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A folder of its own with the package `desen.package/`; dropping it
/// removes that folder only.
struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Project {
        let root = std::env::temp_dir().join(format!(
            "desen-tokens-{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        fs::create_dir_all(root.join("desen.package/pages")).unwrap();
        fs::write(root.join("desen.package/package.dsn"), MANIFEST).unwrap();
        fs::write(root.join("desen.package/pages/home.dsn"), HOME).unwrap();
        Project(root)
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.0.join(relative)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn desen(directory: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_desen")).args(args).current_dir(directory).output().unwrap()
}

fn shown(output: &Output) -> String {
    format!(
        "status {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn tokens_export_then_import_into_another_package_gives_the_same_collection() {
    let from = Project::new("from");
    fs::create_dir_all(from.path("desen.package/variables")).unwrap();
    fs::write(from.path("desen.package/variables/space.dsn"), SPACE).unwrap();
    let exported =
        desen(&from.0, &["tokens", "export", "--package", "desen.package", "--out", "space.tokens.json"]);
    assert_eq!(exported.status.code(), Some(0), "{}", shown(&exported));
    let tokens = fs::read_to_string(from.path("space.tokens.json")).unwrap();
    assert!(tokens.contains("\"$type\": \"dimension\""), "{tokens}");

    // An output inside the package is a usage error and writes nothing.
    let inside = desen(
        &from.0,
        &["tokens", "export", "--package", "desen.package", "--out", "desen.package/x.tokens.json"],
    );
    assert_eq!(inside.status.code(), Some(2), "{}", shown(&inside));
    assert!(!from.path("desen.package/x.tokens.json").exists());

    let to = Project::new("to");
    let file = from.path("space.tokens.json");
    let imported = desen(&to.0, &["tokens", "import", file.to_str().unwrap(), "--package", "desen.package"]);
    assert_eq!(imported.status.code(), Some(0), "{}", shown(&imported));
    assert_eq!(fs::read_to_string(to.path("desen.package/variables/space.dsn")).unwrap(), SPACE);

    // A file that is not a DTCG file name is a usage error.
    let wrong = desen(&to.0, &["tokens", "import", "space.json", "--package", "desen.package"]);
    assert_eq!(wrong.status.code(), Some(2), "{}", shown(&wrong));

    // A refused import exits 1 and leaves the package as it was.
    fs::write(
        to.path("rem.tokens.json"),
        r#"{"space": {"$type": "dimension", "lg": {"$value": {"value": 1, "unit": "rem"}}}}"#,
    )
    .unwrap();
    let refused = desen(&to.0, &["tokens", "import", "rem.tokens.json", "--package", "desen.package"]);
    assert_eq!(refused.status.code(), Some(1), "{}", shown(&refused));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("D4607"), "{}", shown(&refused));
    assert_eq!(fs::read_to_string(to.path("desen.package/variables/space.dsn")).unwrap(), SPACE);
}
