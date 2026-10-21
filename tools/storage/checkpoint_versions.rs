//! Add a Store checkpoint so pre-migration editing clients cannot overwrite it.

use desen_store::{Files, Store};
use std::{
    error::Error,
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const LABEL: &str = "development version migration";

fn checkpoint(path: &Path, expected: &str) -> Result<String> {
    if path.parent().and_then(Path::file_name).and_then(|name| name.to_str()) != Some("staged") {
        return Err("checkpoint accepts only a staged recovery project".into());
    }
    let mut store = Store::open(path)?;
    if store.receipt().prefix != "desen.package" {
        return Err("checkpoint accepts designer source stores, not registry publications".into());
    }
    if store.receipt().parent.as_deref() == Some(expected) && store.receipt().label.as_deref() == Some(LABEL)
    {
        return Ok(store.receipt().id.clone());
    }
    if store.receipt().id != expected {
        return Err("staged project head differs from the expected replay result".into());
    }
    let files = store.read(None)?;
    let time = u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?;
    let revision = store.write(expected, &files, Some(LABEL), time)?;
    if revision.id == expected || revision.parent.as_deref() != Some(expected) || store.read(None)? != files {
        return Err("checkpoint did not retain source or advance its concurrency revision".into());
    }
    Ok(revision.id)
}

fn run() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args == ["--self-test"] {
        let root = std::env::temp_dir().join(format!("desen-version-checkpoint-{}", std::process::id()));
        let path = root.join("staged/project");
        fs::create_dir_all(&path)?;
        let files = Files::from([(
            "package.dsn".into(),
            b"desen 1\n\npackage example/test\n  version: \"0.1.0\"\n".to_vec(),
        )]);
        let source = Store::create(&path, "desen.package", &files, 11)?;
        let old = source.receipt().id.clone();
        let next = checkpoint(&path, &old)?;
        let mut target = Store::open(&path)?;
        let history = target.history()?;
        if next == old
            || history.len() != 2
            || history[1].time_ms != 11
            || target.read(Some(&old))? != files
            || target.write(&old, &files, None, 12).is_ok()
            || checkpoint(&path, &old)? != next
        {
            return Err("checkpoint source/history/stale-client/idempotence test failed".into());
        }
        fs::remove_dir_all(root)?;
        println!("checkpoint self-test: ok (source, old revisions, stale-client refusal, idempotence)");
        return Ok(());
    }
    if args.len() != 2 {
        return Err("usage: checkpoint-versions STAGED_PROJECT EXPECTED_HEAD".into());
    }
    println!("{}", checkpoint(Path::new(&args[0]), &args[1])?);
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("checkpoint: {error}");
        std::process::exit(1);
    }
}
