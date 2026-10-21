//! Explicit offline product-version migration. Only staged Store API writes.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::Path;

use desen_core::base::{
    archive::{Archive, Entry},
    json::{self, Json},
    sha256,
};
use desen_store::{Files, Revision, Store};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
type Mapping = BTreeMap<String, BTreeMap<String, String>>;

fn invalid(message: impl Into<String>) -> Box<dyn Error> {
    std::io::Error::other(message.into()).into()
}

fn text<'a>(value: &'a Json, key: &str) -> Result<&'a str> {
    match value.get(key) {
        Some(Json::String(value)) => Ok(value),
        _ => Err(invalid(format!("missing text field {key}"))),
    }
}

fn hash(bytes: &[u8]) -> String {
    sha256::to_hex(&sha256::sha256(bytes))
}

fn version(mapping: &Mapping, identity: &str, old: &str) -> Result<String> {
    if old.starts_with("0.") {
        return Ok(old.into());
    }
    mapping
        .get(identity)
        .and_then(|versions| versions.get(old))
        .cloned()
        .ok_or_else(|| invalid(format!("unmapped owned product version {identity}@{old}")))
}

fn rewrite_dsn(bytes: &[u8], mapping: &Mapping, manifest: bool) -> Result<Vec<u8>> {
    let mut source = std::str::from_utf8(bytes)?.to_owned();
    if manifest {
        let identity =
            source.lines().find_map(|line| line.strip_prefix("package ")).unwrap_or("").trim().to_owned();
        if mapping.contains_key(&identity) {
            let old = source
                .lines()
                .find_map(|line| line.strip_prefix("  version: \"").and_then(|value| value.strip_suffix('"')))
                .ok_or_else(|| invalid("owned manifest has no canonical version"))?
                .to_owned();
            let new = version(mapping, &identity, &old)?;
            source = source.replace(&format!("  version: \"{old}\""), &format!("  version: \"{new}\""));
        }
    }
    for (identity, versions) in mapping {
        for (old, new) in versions {
            source = source.replace(&format!("\"{identity}@{old}\""), &format!("\"{identity}@{new}\""));
        }
    }
    Ok(source.into_bytes())
}

fn replace_token(source: &str, from: &str, to: &str) -> String {
    let mut result = String::new();
    let mut offset = 0;
    while let Some(found) = source[offset..].find(from) {
        let start = offset + found;
        let end = start + from.len();
        result.push_str(&source[offset..start]);
        let continues = source[end..]
            .chars()
            .next()
            .is_some_and(|next| next.is_ascii_alphanumeric() || matches!(next, '.' | '-' | '+'));
        result.push_str(if continues { &source[start..end] } else { to });
        offset = end;
    }
    result.push_str(&source[offset..]);
    result
}

fn rewrite_text(bytes: &[u8], mapping: &Mapping, manifest: bool, docs: bool) -> Result<Vec<u8>> {
    let mut source = String::from_utf8(rewrite_dsn(bytes, mapping, manifest)?)?;
    for (identity, versions) in mapping {
        for (old, new) in versions {
            source = replace_token(&source, &format!("{identity}@{old}"), &format!("{identity}@{new}"));
        }
    }
    let mut offset = 0;
    while let Some(found) = source[offset..].find("1.0.0-beta.") {
        let start = offset + found;
        let digits = start + "1.0.0-beta.".len();
        let end = digits + source[digits..].bytes().take_while(u8::is_ascii_digit).count();
        let preceding = &source[..start];
        let unrelated = preceding.ends_with('@')
            && !preceding.ends_with("desen@")
            && !mapping.keys().any(|identity| preceding.ends_with(&format!("{identity}@")));
        if end > digits && !unrelated {
            let replacement = format!("0.1.0-dev.{}", &source[digits..end]);
            source.replace_range(start..end, &replacement);
            offset = start + replacement.len();
        } else {
            offset = digits;
        }
    }
    source = replace_token(&source, "desen@beta", "desen@dev");
    if docs {
        source = replace_token(&source, "desen 1.0.0", "desen 0.1.0");
    }
    Ok(source.into_bytes())
}

fn rewrite_archive(bytes: &[u8], mapping: &Mapping, docs: bool) -> Result<Vec<u8>> {
    let entries = Archive::read(bytes)
        .map_err(|error| invalid(error.to_string()))?
        .into_entries()
        .into_iter()
        .map(|entry| {
            let bytes = if [".dsn", ".md", ".json"].iter().any(|extension| entry.path.ends_with(extension)) {
                rewrite_text(
                    &entry.bytes,
                    mapping,
                    entry.path.rsplit('/').next() == Some("package.dsn"),
                    docs,
                )?
            } else {
                entry.bytes
            };
            Ok(Entry { path: entry.path, bytes })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Archive::from_entries(entries).map_err(|error| invalid(error.to_string()))?.to_bytes())
}

fn set(value: &mut Json, key: &str, replacement: Json) -> Result<()> {
    let Json::Object(members) = value else {
        return Err(invalid("publication metadata is not an object"));
    };
    let member = members
        .iter_mut()
        .find(|(name, _)| name == key)
        .ok_or_else(|| invalid("publication metadata field is absent"))?;
    member.1 = replacement;
    Ok(())
}

fn snapshot(root: &Path, revision: &Revision, cache: &mut BTreeMap<String, Vec<u8>>) -> Result<Files> {
    let mut files = Files::new();
    for (path, digest) in &revision.files {
        if !cache.contains_key(digest) {
            let object = root.join("history/objects").join(digest);
            if fs::symlink_metadata(&object)?.file_type().is_symlink() {
                return Err(invalid("symlink in original store objects"));
            }
            let bytes = fs::read(object)?;
            if hash(&bytes) != *digest {
                return Err(invalid("original history object hash differs"));
            }
            cache.insert(digest.clone(), bytes);
        }
        files.insert(path.clone(), cache[digest].clone());
    }
    Ok(files)
}

fn migrate(store: &Json, mapping: &Mapping) -> Result<Json> {
    let source = Path::new(text(store, "source")?);
    let output = Path::new(text(store, "output")?);
    let identity = text(store, "identity")?;
    let kind = text(store, "kind")?;
    let docs = identity == "desen/run-docs";
    if !mapping.contains_key(identity) || !matches!(kind, "project" | "registry") || output.exists() {
        return Err(invalid("migration needs an owned identity and absent staged output"));
    }
    if source.parent().and_then(Path::file_name).and_then(|name| name.to_str()) != Some("read-copy")
        || output.parent().and_then(Path::file_name).and_then(|name| name.to_str()) != Some("staged")
        || source.parent().and_then(Path::parent) != output.parent().and_then(Path::parent)
    {
        return Err(invalid(
            "migration reads a recovery read-copy and writes its sibling staged directory only",
        ));
    }
    let original = Store::open(source)?;
    if original.receipt().id != text(store, "head")? {
        return Err(invalid("source head changed"));
    }
    let mut revisions = original.history()?;
    revisions.reverse();
    fs::create_dir(output)?;
    let mut objects = BTreeMap::new();
    let mut transformed = BTreeMap::<(u8, String), Vec<u8>>::new();
    let mut destination: Option<Store> = None;
    let mut changed_files = 0usize;
    let mut changed_revisions = 0usize;
    let mut expected = Vec::new();
    for (index, revision) in revisions.iter().enumerate() {
        let files = snapshot(source, revision, &mut objects)?;
        let mut next = Files::new();
        for (path, bytes) in &files {
            let category = if path == "archive.dsnpkg" && kind == "registry" {
                3
            } else if path.rsplit('/').next() == Some("package.dsn") {
                2
            } else if [".dsn", ".md", ".json"].iter().any(|extension| path.ends_with(extension)) {
                1
            } else {
                0
            };
            let digest = revision.files[path].clone();
            let key = (category, digest);
            if !transformed.contains_key(&key) {
                let value = match category {
                    3 => rewrite_archive(bytes, mapping, docs)?,
                    1 | 2 => rewrite_text(bytes, mapping, category == 2, docs)?,
                    _ => bytes.clone(),
                };
                transformed.insert(key.clone(), value);
            }
            next.insert(path.clone(), transformed[&key].clone());
        }
        if kind == "registry" {
            let mut metadata =
                json::parse_bytes(&next["publication.json"]).map_err(|error| invalid(error.to_string()))?;
            if text(&metadata, "identity")? != identity {
                return Err(invalid("registry identity changed within history"));
            }
            let old = text(&metadata, "version")?.to_owned();
            set(&mut metadata, "version", Json::String(version(mapping, identity, &old)?))?;
            set(&mut metadata, "hash", Json::String(hash(&next["archive.dsnpkg"])))?;
            next.insert("publication.json".into(), metadata.to_text().into_bytes());
        }
        let label = if kind == "registry" {
            revision.label.as_deref().map(|old| version(mapping, identity, old)).transpose()?
        } else {
            revision
                .label
                .as_deref()
                .map(|old| {
                    if mapping[identity].contains_key(old) {
                        version(mapping, identity, old)
                    } else {
                        String::from_utf8(rewrite_text(old.as_bytes(), mapping, false, docs)?)
                            .map_err(|error| invalid(error.to_string()))
                    }
                })
                .transpose()?
        };
        let changed = files.iter().filter(|(path, bytes)| next.get(*path) != Some(*bytes)).count();
        changed_files += changed;
        changed_revisions += usize::from(changed > 0 || label != revision.label);
        let written = if let Some(target) = &mut destination {
            let previous = target.receipt().id.clone();
            target.write(&previous, &next, label.as_deref(), revision.time_ms)?
        } else {
            let target = if let Some(label) = &label {
                Store::create_named(output, &revision.prefix, &next, label, revision.time_ms)?
            } else {
                Store::create(output, &revision.prefix, &next, revision.time_ms)?
            };
            let written = target.receipt().clone();
            destination = Some(target);
            written
        };
        let expected_files =
            next.iter().map(|(path, bytes)| (path.clone(), hash(bytes))).collect::<BTreeMap<_, _>>();
        if written.id != revision.id
            || written.parent != revision.parent
            || written.time_ms != revision.time_ms
            || written.label != label
            || written.prefix != revision.prefix
            || written.files != expected_files
        {
            return Err(invalid(
                "Store replay did not preserve revision identity, order or transformed source",
            ));
        }
        expected.push(written);
        if (index + 1) % 50 == 0 {
            eprintln!("migration {kind} {identity}: {}/{} staged", index + 1, revisions.len());
        }
    }
    let destination = destination.ok_or_else(|| invalid("empty history"))?;
    let mut actual = destination.history()?;
    actual.reverse();
    if actual != expected {
        return Err(invalid("staged history failed final comparison"));
    }
    let mut final_objects = BTreeMap::new();
    for revision in &actual {
        snapshot(output, revision, &mut final_objects)?;
    }
    let latest = destination.read(None)?;
    if latest
        != snapshot(output, actual.last().ok_or_else(|| invalid("missing staged head"))?, &mut final_objects)?
    {
        return Err(invalid("staged mirror and committed head differ"));
    }
    eprintln!("migration {kind} {identity}: complete ({} revisions)", revisions.len());
    Ok(Json::Object(vec![
        ("kind".into(), Json::String(kind.into())),
        ("identity".into(), Json::String(identity.into())),
        ("revisions".into(), Json::Number(revisions.len() as f64)),
        ("changed_revisions".into(), Json::Number(changed_revisions as f64)),
        ("changed_file_occurrences".into(), Json::Number(changed_files as f64)),
        ("head".into(), Json::String(destination.receipt().id.clone())),
        ("revision_metadata_preserved".into(), Json::Bool(true)),
        ("all_objects_verified".into(), Json::Bool(true)),
    ]))
}

fn run() -> Result<()> {
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    if arguments == ["--self-test"] {
        return self_test();
    }
    if arguments.len() != 2 {
        return Err(invalid("usage: migrate-versions PRIVATE_PLAN_JSON RESULT_JSON"));
    }
    let plan = json::parse_bytes(&fs::read(&arguments[0])?).map_err(|error| invalid(error.to_string()))?;
    let Some(Json::Object(entries)) = plan.get("mappings") else {
        return Err(invalid("missing mappings"));
    };
    let mut mapping = Mapping::new();
    for (identity, value) in entries {
        let Json::Object(versions) = value else {
            return Err(invalid("invalid version mapping"));
        };
        let mut values = BTreeMap::new();
        for (old, value) in versions {
            let Json::String(new) = value else {
                return Err(invalid("invalid target version"));
            };
            if old.starts_with("0.") || !new.starts_with("0.") {
                return Err(invalid("mapping must retain existing development versions"));
            }
            values.insert(old.clone(), new.clone());
        }
        mapping.insert(identity.clone(), values);
    }
    let Some(Json::Array(stores)) = plan.get("stores") else {
        return Err(invalid("missing stores"));
    };
    let mut results = Vec::new();
    for store in stores {
        results.push(migrate(store, &mapping)?);
    }
    fs::write(
        &arguments[1],
        Json::Object(vec![
            ("status".into(), Json::String("staged-not-activated".into())),
            (
                "method".into(),
                Json::String("Store::create/create_named/write; original history files never edited".into()),
            ),
            ("stores".into(), Json::Array(results)),
        ])
        .to_text(),
    )?;
    Ok(())
}

fn self_test() -> Result<()> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
    let root = std::env::temp_dir().join(format!("desen-version-migration-{}-{now}", std::process::id()));
    fs::create_dir(&root)?;
    let mapping = Mapping::from([(
        "desen/playground".into(),
        BTreeMap::from([("2.0.0".into(), "0.0.2".into()), ("3.0.1".into(), "0.1.0".into())]),
    )]);
    let sample = b"desen@1.0.0-beta.12 desen@beta desen 1.0.0 engine 1.0.0 acme/product@1.0.0-beta.12 desen/playground@2.0.0";
    let normalized = String::from_utf8(rewrite_text(sample, &mapping, false, true)?)?;
    if normalized
        != "desen@0.1.0-dev.12 desen@dev desen 0.1.0 engine 1.0.0 acme/product@1.0.0-beta.12 desen/playground@0.0.2"
    {
        return Err(invalid("self-test text normalization changed another owner's or protocol version"));
    }
    let design = |old: &str| {
        Files::from([
            (
                "package.dsn".into(),
                format!("desen 1\n\npackage desen/playground\n  version: \"{old}\"\n  engine: \"1.0\"\n")
                    .into_bytes(),
            ),
            (
                "templates/pin.dsn".into(),
                format!("thing child\n  structure.package: \"desen/playground@{old}\"\n").into_bytes(),
            ),
            ("assets/raw.bin".into(), vec![0, 255, 1, 128]),
        ])
    };
    for kind in ["project", "registry"] {
        let source = root.join("read-copy").join(kind);
        let output = root.join("staged").join(kind);
        fs::create_dir_all(source.parent().ok_or_else(|| invalid("missing source parent"))?)?;
        fs::create_dir(&source)?;
        fs::create_dir_all(output.parent().ok_or_else(|| invalid("missing output parent"))?)?;
        let publication = |old: &str| -> Result<Files> {
            let archive = Archive::from_entries(
                design(old).into_iter().map(|(path, bytes)| Entry { path, bytes }).collect(),
            )
            .map_err(|error| invalid(error.to_string()))?
            .to_bytes();
            let metadata = Json::Object(vec![
                ("identity".into(), Json::String("desen/playground".into())),
                ("version".into(), Json::String(old.into())),
                ("engine".into(), Json::String("1.0".into())),
                ("hash".into(), Json::String(hash(&archive))),
            ])
            .to_text()
            .into_bytes();
            Ok(Files::from([("archive.dsnpkg".into(), archive), ("publication.json".into(), metadata)]))
        };
        let first = if kind == "project" { design("2.0.0") } else { publication("2.0.0")? };
        let second = if kind == "project" { design("3.0.1") } else { publication("3.0.1")? };
        let first_label = if kind == "project" { "saved" } else { "2.0.0" };
        let mut store = Store::create_named(
            &source,
            if kind == "project" { "desen.package" } else { "publication" },
            &first,
            first_label,
            11,
        )?;
        let previous = store.receipt().id.clone();
        store.write(&previous, &second, if kind == "project" { None } else { Some("3.0.1") }, 22)?;
        let before = store.export()?;
        let plan = Json::Object(vec![
            ("source".into(), Json::String(source.to_string_lossy().into_owned())),
            ("output".into(), Json::String(output.to_string_lossy().into_owned())),
            ("identity".into(), Json::String("desen/playground".into())),
            ("kind".into(), Json::String(kind.into())),
            ("head".into(), Json::String(store.receipt().id.clone())),
        ]);
        migrate(&plan, &mapping)?;
        let target = Store::open(&output)?;
        if store.export()? != before
            || target.receipt().id != store.receipt().id
            || target.receipt().time_ms != 22
        {
            return Err(invalid("self-test source preservation or revision metadata failed"));
        }
        let files = target.read(None)?;
        let source_files = if kind == "registry" {
            let metadata =
                json::parse_bytes(&files["publication.json"]).map_err(|error| invalid(error.to_string()))?;
            if text(&metadata, "version")? != "0.1.0"
                || text(&metadata, "hash")? != hash(&files["archive.dsnpkg"])
                || text(&metadata, "engine")? != "1.0"
                || target.receipt().label.as_deref() != Some("0.1.0")
            {
                return Err(invalid("self-test registry metadata failed"));
            }
            Archive::read(&files["archive.dsnpkg"])
                .map_err(|error| invalid(error.to_string()))?
                .into_entries()
                .into_iter()
                .map(|entry| (entry.path, entry.bytes))
                .collect::<Files>()
        } else {
            files
        };
        if !std::str::from_utf8(&source_files["package.dsn"])?.contains("version: \"0.1.0\"")
            || !std::str::from_utf8(&source_files["templates/pin.dsn"])?.contains("desen/playground@0.1.0")
            || source_files["assets/raw.bin"] != vec![0, 255, 1, 128]
        {
            return Err(invalid("self-test transformed source or unchanged binary asset failed"));
        }
        if migrate(&plan, &mapping).is_ok() {
            return Err(invalid("self-test existing output was accepted"));
        }
    }
    fs::remove_dir_all(root)?;
    println!(
        "migration self-test: ok (project and registry replay, source/asset/protocol preservation, rewritten hashes/pins, existing-output refusal)"
    );
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("version migration: {error}");
        std::process::exit(1);
    }
}
