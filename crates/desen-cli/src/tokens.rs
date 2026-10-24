//! `desen tokens import|export` (09 §11): DTCG 2025.10 token files through
//! the same authoring session as `desen api --package <p> --mode existing`.
//! Import runs `tokens-import`, applies its proposal and saves the change
//! set with the host's guarded save; export runs `tokens-export` and
//! writes the files atomically. Neither knows a codec of its own.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use desen_core::authoring::Session;
use desen_core::base::json::Json;

use crate::{host, package};

pub const USAGE: &str = "desen tokens import <file.tokens.json|file.resolver.json> [--package <path>]\n       desen tokens export [--package <path>] [--collection <name>]... --out <file.tokens.json> [--resolver <file.resolver.json>]";

pub fn command(args: &[String]) -> ExitCode {
    let result = match args.first().map(String::as_str) {
        Some("import") => import(&args[1..]),
        Some("export") => export(&args[1..]),
        Some("--help") if args.len() == 1 => {
            println!("usage: {USAGE}");
            return ExitCode::SUCCESS;
        }
        _ => Err(Failure::usage("expected `import` or `export`")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            if !failure.message.is_empty() {
                eprintln!("desen tokens: {}", failure.message);
            }
            if failure.exit == 2 {
                eprintln!("usage: {USAGE}");
            }
            ExitCode::from(failure.exit)
        }
    }
}

struct Failure {
    exit: u8,
    message: String,
}

impl Failure {
    fn usage(message: impl Into<String>) -> Failure {
        Failure { exit: 2, message: message.into() }
    }

    fn failed(message: impl Into<String>) -> Failure {
        Failure { exit: 1, message: message.into() }
    }
}

fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(name, value)| (name.to_string(), value)).collect())
}

fn text(value: &str) -> Json {
    Json::String(value.to_string())
}

/// Opens the package as `desen api --package <p> --mode existing` does.
fn open(given: Option<&Path>, session: &mut Session) -> Result<(host::Package, PathBuf), Failure> {
    let cwd = std::env::current_dir().map_err(|e| Failure::usage(e.to_string()))?;
    let folder = package::package_folder(given, &cwd).map_err(Failure::usage)?;
    let args = ["--package".to_string(), folder.display().to_string(), "--mode".into(), "existing".into()];
    let options = host::parse_args(&args)
        .map_err(Failure::usage)?
        .ok_or_else(|| Failure::usage("no package folder"))?;
    let opened = host::Package::open(&options, session)
        .map_err(|refusal| Failure { exit: refusal.exit, message: refusal.message })?;
    Ok((opened, folder))
}

fn call(session: &mut Session, method: &str, mut fields: Vec<(&str, Json)>) -> Json {
    let mut request = vec![("api", Json::Number(1.0)), ("id", text("tokens")), ("method", text(method))];
    request.append(&mut fields);
    session.handle(&object(request))
}

fn revision(session: &Session) -> Json {
    session.revision().as_deref().map_or(Json::Null, text)
}

/// `<path>:<line>:<col>: <E|W> <code> <message>` for each diagnostic of a
/// response's JSON list (09 §11 item 4).
fn print_diagnostics(list: Option<&Json>) -> bool {
    let mut error = false;
    let Some(Json::Array(items)) = list else { return false };
    for d in items {
        let field = |name: &str| match d.get(name) {
            Some(Json::String(s)) => s.clone(),
            _ => String::new(),
        };
        let severity = if field("severity") == "warning" { "W" } else { "E" };
        error |= severity == "E";
        let at = match d.get("location") {
            Some(location) => match (location.get("line"), location.get("column")) {
                (Some(Json::Number(l)), Some(Json::Number(c))) => format!(":{l}:{c}"),
                _ => String::new(),
            },
            None => String::new(),
        };
        eprintln!("{}{at}: {severity} {} {}", field("file"), field("code"), field("message"));
    }
    error
}

fn refused(response: &Json) -> Option<Failure> {
    if response.get("ok") == Some(&Json::Bool(true)) {
        return None;
    }
    let error = response.get("error");
    print_diagnostics(error.and_then(|e| e.get("diagnostics")));
    let message = match error.and_then(|e| e.get("message")) {
        Some(Json::String(message)) => message.clone(),
        _ => "the request was refused".to_string(),
    };
    Some(Failure::failed(message))
}

/// A relative reference without `..`, read from `base`.
fn read_beside(base: &Path, path: &str) -> Result<String, Failure> {
    if path.is_empty() || path.starts_with('/') || path.split('/').any(|part| part == ".." || part.is_empty())
    {
        return Err(Failure::failed(format!("`{path}` is not a relative path without `..`")));
    }
    let bytes = fs::read(base.join(path)).map_err(|e| Failure::failed(format!("{path}: {e}")))?;
    String::from_utf8(bytes).map_err(|_| Failure::failed(format!("{path}: E D4601 not UTF-8")))
}

fn import(args: &[String]) -> Result<(), Failure> {
    let (mut file, mut given) = (None, None);
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--package" => {
                given =
                    Some(PathBuf::from(rest.next().ok_or_else(|| Failure::usage("--package needs a path"))?))
            }
            other if other.starts_with('-') => {
                return Err(Failure::usage(format!("unknown option `{other}`")));
            }
            other if file.is_none() => file = Some(PathBuf::from(other)),
            other => return Err(Failure::usage(format!("unexpected `{other}`"))),
        }
    }
    let file = file.ok_or_else(|| Failure::usage("expected a token file"))?;
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
    let resolver = name.ends_with(".resolver.json");
    if !(resolver || name.ends_with(".tokens") || name.ends_with(".tokens.json")) {
        return Err(Failure::usage("a token file is `*.tokens`, `*.tokens.json` or `*.resolver.json`"));
    }
    let base = file.parent().map(Path::to_path_buf).unwrap_or_default();
    let main = read_beside(&base, &name)?;
    let mut files = vec![(name.clone(), text(&main))];
    if resolver {
        for path in resolver_files(&main) {
            if files.iter().all(|(p, _)| *p != path) {
                let content = read_beside(&base, &path)?;
                files.push((path, text(&content)));
            }
        }
    }
    let mut session = Session::new();
    let (mut opened, _) = open(given.as_deref(), &mut session)?;
    let key = if resolver { "resolver" } else { "tokens" };
    let expected = revision(&session);
    let response = call(
        &mut session,
        "tokens-import",
        vec![("expected_revision", expected), ("files", Json::Object(files)), (key, text(&name))],
    );
    if let Some(failure) = refused(&response) {
        return Err(failure);
    }
    let result = response.get("result");
    print_diagnostics(result.and_then(|r| r.get("diagnostics")));
    if matches!(result.and_then(|r| r.get("commands")), Some(Json::Array(c)) if c.is_empty()) {
        return Ok(());
    }
    let Some(Json::String(proposal)) = result.and_then(|r| r.get("proposal")) else {
        return Err(Failure::failed("no proposal"));
    };
    let proposal = proposal.clone();
    let expected = revision(&session);
    let applied =
        call(&mut session, "apply", vec![("expected_revision", expected), ("proposal", text(&proposal))]);
    if let Some(failure) = refused(&applied) {
        return Err(failure);
    }
    let changes = call(&mut session, "change-set", Vec::new());
    if let Some(failure) = refused(&changes) {
        return Err(failure);
    }
    let Some(sequence) = changes.get("result").and_then(|r| r.get("sequence")).cloned() else {
        return Err(Failure::failed("no change set"));
    };
    let saved = opened.save_call(&mut session, &object(vec![("expected_sequence", sequence)]));
    refused(&saved).map_or(Ok(()), Err)
}

/// The relative file references of a resolver document, in document order.
fn resolver_files(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(root) = desen_core::base::json::parse(text) else { return out };
    let mut pending = vec![&root];
    while let Some(node) = pending.pop() {
        match node {
            Json::Object(members) => {
                for (name, value) in members.iter().rev() {
                    match (name.as_str(), value) {
                        ("$ref", Json::String(target)) if !target.starts_with('#') => {
                            let path = target.split('#').next().unwrap_or_default().to_string();
                            if !out.contains(&path) {
                                out.push(path);
                            }
                        }
                        _ => pending.push(value),
                    }
                }
            }
            Json::Array(items) => pending.extend(items.iter().rev()),
            _ => {}
        }
    }
    out
}

fn export(args: &[String]) -> Result<(), Failure> {
    let (mut given, mut out, mut resolver, mut names) = (None, None, None, Vec::new());
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = || rest.next().cloned().ok_or_else(|| Failure::usage(format!("{arg} needs a value")));
        match arg.as_str() {
            "--package" => given = Some(PathBuf::from(value()?)),
            "--out" => out = Some(PathBuf::from(value()?)),
            "--resolver" => resolver = Some(PathBuf::from(value()?)),
            "--collection" => names.push(text(&value()?)),
            other => return Err(Failure::usage(format!("unexpected `{other}`"))),
        }
    }
    let out = out.ok_or_else(|| Failure::usage("--out names the token file"))?;
    let mut session = Session::new();
    let (_, folder) = open(given.as_deref(), &mut session)?;
    for path in std::iter::once(&out).chain(resolver.iter()) {
        if inside(&folder, path) {
            return Err(Failure::usage(format!("{} is inside the package", path.display())));
        }
    }
    let fields = if names.is_empty() { Vec::new() } else { vec![("collections", Json::Array(names))] };
    let response = call(&mut session, "tokens-export", fields);
    if let Some(failure) = refused(&response) {
        return Err(failure);
    }
    let result = response.get("result");
    print_diagnostics(result.and_then(|r| r.get("diagnostics")));
    let tokens = match result.and_then(|r| r.get("tokens")) {
        Some(Json::String(tokens)) => tokens.clone(),
        _ => return Err(Failure::failed("no token text")),
    };
    let modes = match result.and_then(|r| r.get("resolver")) {
        Some(Json::String(text)) => Some(text.clone()),
        _ => None,
    };
    if modes.is_some() && resolver.is_none() {
        return Err(Failure::usage("the export has modes: give --resolver <file.resolver.json>"));
    }
    write_atomic(&out, &tokens)?;
    if let (Some(path), Some(text)) = (&resolver, &modes) {
        write_atomic(path, text)?;
    }
    Ok(())
}

/// Whether `path` would be written inside the package folder.
fn inside(folder: &Path, path: &Path) -> bool {
    let folder = fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let parent = fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
    parent.starts_with(&folder)
}

/// Writes beside the target, then renames over it.
fn write_atomic(path: &Path, text: &str) -> Result<(), Failure> {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("tokens");
    let temporary = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    fs::write(&temporary, text)
        .and_then(|()| fs::rename(&temporary, path))
        .map_err(|e| Failure::failed(format!("{}: {e}", path.display())))
}
