//! The CLI's filesystem-independent operations. Hosts supply immutable
//! file bytes; the language checker and formatter remain the Rust core.

#![forbid(unsafe_code)]

use desen_core::base::{
    base64,
    json::{self, Json},
};
use desen_core::binding::{Contract, MemberKind};
use desen_core::check::{check_folder, diagnostic_json};
use desen_core::compile::Program;
use desen_core::diag::{Diagnostic, sort_and_dedup};
use desen_core::syntax::document::FileKind;
use desen_core::syntax::{format_file, parse_file};
use desen_core::types::Type;

pub fn execute(input: &[u8]) -> Vec<u8> {
    match run(input) {
        Ok(value) => value.to_text().into_bytes(),
        Err(message) => {
            Json::Object(vec![("exit".into(), Json::Number(2.0)), ("error".into(), Json::String(message))])
                .to_text()
                .into_bytes()
        }
    }
}

fn run(input: &[u8]) -> Result<Json, String> {
    let input = json::parse_bytes(input).map_err(|error| error.to_string())?;
    let operation = match input.get("operation") {
        Some(Json::String(s)) => s.as_str(),
        _ => return Err("missing CLI operation".into()),
    };
    if operation == "version" {
        let (major, minor, patch) = desen_core::engine::load::ENGINE_VERSION;
        return Ok(Json::Object(vec![
            ("exit".into(), Json::Number(0.0)),
            ("version".into(), Json::String(format!("{major}.{minor}.{patch}"))),
        ]));
    }
    let Some(Json::Object(given)) = input.get("files") else {
        return Err("missing files".into());
    };
    let mut files = Vec::new();
    for (path, encoded) in given {
        let Some(bytes) = (match encoded {
            Json::String(encoded) => base64::decode(encoded),
            _ => None,
        }) else {
            return Err("invalid file bytes".into());
        };
        if !desen_core::base::archive::is_valid_path(path)
            || path.contains('\\')
            || path.split('/').any(|part| part == "..")
            || files.iter().any(|(name, _)| name == path)
        {
            return Err("invalid or repeated relative file path".into());
        }
        files.push((path.clone(), bytes));
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let not_regular = match input.get("notRegular") {
        Some(Json::Array(items)) => items
            .iter()
            .filter_map(|item| match item {
                Json::String(path) => Some(path.clone()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    if operation == "merge" {
        let path = match input.get("path") {
            Some(Json::String(path))
                if path.ends_with(".dsn")
                    && desen_core::base::archive::is_valid_path(path)
                    && !path.contains(['\\', ':'])
                    && !path.chars().any(char::is_control) =>
            {
                path
            }
            _ => return Err("merge needs its actual package-relative .dsn path".into()),
        };
        if !not_regular.is_empty() || files.len() != 3 {
            return Err("merge needs exactly base, ours and theirs".into());
        }
        let version = |name: &str| {
            files
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, bytes)| bytes.as_slice())
                .ok_or_else(|| format!("merge has no {name} source"))
        };
        let merged = desen_core::editor::merge_driver::merge_driver(
            path,
            version("base")?,
            version("ours")?,
            version("theirs")?,
        )
        .map_err(|error| format!("cannot render merge: {error:?}"))?;
        return Ok(Json::Object(vec![
            ("exit".into(), Json::Number(if merged.conflicted { 1.0 } else { 0.0 })),
            ("conflicted".into(), Json::Bool(merged.conflicted)),
            ("source".into(), Json::String(base64::encode(&merged.bytes))),
        ]));
    }
    let (package, mut diagnostics) = check_folder(&files, &not_regular);
    if operation == "bindings" {
        let package = package.ok_or("the published package did not parse")?;
        if diagnostics.iter().any(Diagnostic::is_error) {
            return Err("the published package failed its checker".into());
        }
        let contract = Contract::of(&package);
        let mut data = Vec::new();
        let mut actions = Vec::new();
        for member in contract.members() {
            let method = if member.kind == MemberKind::Data { "get" } else { "post" };
            let mut fields = vec![(method.into(), Json::String(String::new()))];
            if matches!(member.result, Type::Stream(_)) {
                fields.push(("stream".into(), Json::String(String::new())));
            }
            if member.paginated {
                fields.push((
                    "page".into(),
                    Json::Object(vec![
                        ("kind".into(), Json::String(String::new())),
                        ("param".into(), Json::String(String::new())),
                    ]),
                ));
            }
            if !member.errors.is_empty() {
                fields.push((
                    "errors".into(),
                    Json::Object(
                        member
                            .errors
                            .iter()
                            .map(|kind| (kind.to_string(), Json::Array(Vec::new())))
                            .collect(),
                    ),
                ));
            }
            let entry = (member.name.to_string(), Json::Object(fields));
            if member.kind == MemberKind::Data {
                data.push(entry);
            } else {
                actions.push(entry);
            }
        }
        let identity = format!("{}/{}", package.manifest.owner, package.manifest.name);
        let bindings = Json::Object(vec![
            ("desen".into(), Json::Number(package.language as f64)),
            ("package".into(), Json::String(identity.clone())),
            ("api".into(), Json::String(String::new())),
            ("data".into(), Json::Object(data)),
            ("actions".into(), Json::Object(actions)),
        ]);
        let option = |name: &str| {
            package.manifest.options.iter().find(|(key, _)| key == name).and_then(|(_, member)| match &member
                .value
            {
                desen_core::value::Value::Text(text) => Some(text.as_ref()),
                _ => None,
            })
        };
        let version = option("version").ok_or("published package has no version")?;
        let engine = option("engine").ok_or("published package has no engine requirement")?;
        return Ok(Json::Object(vec![
            ("exit".into(), Json::Number(0.0)),
            ("identity".into(), Json::String(identity)),
            ("version".into(), Json::String(version.into())),
            ("engine".into(), Json::String(engine.into())),
            ("bindings".into(), bindings),
        ]));
    }
    if operation == "check" {
        if let Some(package) = &package {
            diagnostics.extend(Program::unimplemented(package));
            if let Some(Json::String(bindings)) = input.get("bindings") {
                diagnostics.extend(desen_core::binding::deploy_check(bindings.as_bytes(), package));
            }
            sort_and_dedup(&mut diagnostics);
        }
        let exit = if diagnostics.iter().any(Diagnostic::is_error) { 1.0 } else { 0.0 };
        return Ok(Json::Object(vec![
            ("exit".into(), Json::Number(exit)),
            ("diagnostics".into(), Json::Array(diagnostics.iter().map(diagnostic_json).collect())),
        ]));
    }
    if operation != "fmt" {
        return Err(format!("unknown CLI operation `{operation}`"));
    }
    let mut changed = Vec::new();
    let mut diagnostics =
        not_regular.iter().map(|path| desen_core::syntax::not_regular_entry(path)).collect::<Vec<_>>();
    for (path, bytes) in &files {
        if !path.ends_with(".dsn")
            || ["packages/", "embedded/", "assets/"].iter().any(|prefix| path.starts_with(prefix))
            || FileKind::of_path(path).is_none()
        {
            continue;
        }
        let (file, found) = parse_file(path, bytes);
        let Some(file) = file else {
            diagnostics.extend(found);
            continue;
        };
        match format_file(&file) {
            Some(text) if text.as_bytes() != bytes.as_slice() => {
                changed.push((path.clone(), Json::String(base64::encode(text.as_bytes()))))
            }
            Some(_) => {}
            None => diagnostics.push(
                Diagnostic::new("D6204", "The file holds a node that has no canonical text.").in_file(path),
            ),
        }
    }
    Ok(Json::Object(vec![
        ("exit".into(), Json::Number(if diagnostics.iter().any(Diagnostic::is_error) { 1.0 } else { 0.0 })),
        ("files".into(), Json::Object(changed)),
        ("diagnostics".into(), Json::Array(diagnostics.iter().map(diagnostic_json).collect())),
    ]))
}
