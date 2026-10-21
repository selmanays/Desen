//! Offline adoption of an existing designer store. Its committed history is
//! copied verbatim; ordinary folder imports remain a separate user action.

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::path::{Path, PathBuf};

use desen_core::base::{json::Json, sha256};
use desen_store::{Files, Index, Revision, Store};

use crate::{
    Error, MAX_PROJECT_BYTES, MAX_PROJECT_FILES, auth, ensure_snapshot_size, project_json, storage,
    targets::Targets,
};

pub(crate) fn adopt(
    root: &Path,
    email: &str,
    source: &Path,
    project_id: &str,
    metadata: &Json,
) -> Result<Json, Error> {
    if !storage::identifier(project_id) {
        return Err(Error::Invalid("project id must be 32 lowercase hexadecimal characters".into()));
    }
    let metadata = normalize_metadata(metadata)?;
    let metadata_bytes = metadata.to_text().into_bytes();
    let root = storage::root(root)?;
    let account = auth::existing_account(&root, email)?;
    storage::directory(&root.join("accounts"))?;
    let account_root = root.join("accounts").join(&account.id);
    storage::directory(&account_root)?;
    for name in ["projects", "metadata", "adoptions"] {
        storage::directory(&account_root.join(name))?;
    }
    // Operators stop the serving process before adoption. This lock also
    // serializes independent operators acting on this account.
    let _lock = desen_store::lock_directory(&account_root, "adoptions")?;
    let source_snapshot = snapshot(source)?;
    let digest = snapshot_digest(&source_snapshot);
    let index = validate_history(&source_snapshot.files)?;
    let provenance = Json::Object(vec![
        ("version".into(), Json::Number(1.0)),
        ("source_sha256".into(), Json::String(digest)),
        ("metadata_sha256".into(), Json::String(storage::digest(&metadata_bytes))),
        ("revision".into(), Json::String(index.head.clone())),
    ]);
    let provenance_path = account_root.join("adoptions").join(format!("{project_id}.json"));
    if let Some(bytes) = optional_record(&provenance_path)?
        && storage::parse(&bytes)? != provenance
    {
        return Err(Error::Invalid("project id was adopted from different source or metadata".into()));
    }
    let destination = account_root.join("projects").join(project_id);
    let metadata_path = account_root.join("metadata").join(format!("{project_id}.json"));
    let existing_metadata = optional_record(&metadata_path)?;
    if let Some(bytes) = &existing_metadata
        && normalize_metadata(&storage::parse(bytes)?)? != metadata
    {
        return Err(Error::Invalid("project id already has different metadata".into()));
    }
    let destination_exists = match fs::symlink_metadata(&destination) {
        Ok(_) => {
            storage::existing_directory(&destination)?;
            if snapshot(&destination)? != source_snapshot {
                return Err(Error::Invalid("project id already contains a different store".into()));
            }
            true
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if existing_metadata.is_some() {
                return Err(Error::Invalid("existing project metadata has no store".into()));
            }
            false
        }
        Err(error) => return Err(error.into()),
    };

    let temporary = account_root.join("projects").join(format!(".adopt-{}", storage::random_identifier()?));
    storage::new_directory(&temporary)?;
    let pending = Pending(temporary);
    write_snapshot(&pending.0, &source_snapshot)?;
    // Store::open may repair a mirror. Run it only on the private copy and
    // reject that repair rather than silently changing the source project.
    let store = Store::open(&pending.0)?;
    store.export()?;
    if snapshot(&pending.0)? != source_snapshot {
        return Err(Error::Invalid("source mirror differs from its committed revision".into()));
    }
    let revision = store.receipt().clone();
    drop(store);
    if snapshot(source)? != source_snapshot {
        return Err(Error::Invalid("source changed during adoption".into()));
    }
    if optional_record(&provenance_path)?.is_none() {
        storage::create_file(&provenance_path, provenance.to_text().as_bytes())?;
    }
    if !destination_exists {
        fs::rename(&pending.0, &destination)?;
        File::open(account_root.join("projects"))?.sync_all()?;
    }
    // Lists discover metadata only. A crash after the directory rename can
    // be completed by repeating the same id and source, without a new project.
    if existing_metadata.is_none() {
        storage::create_file(&metadata_path, &metadata_bytes)?;
    }
    let name = match metadata.get("name") {
        Some(Json::String(name)) => name,
        _ => return Err(Error::Invalid("project metadata has no name".into())),
    };
    let Json::Object(mut receipt) = project_json(project_id, name, &revision) else {
        return Err(Error::Invalid("project receipt is not an object".into()));
    };
    receipt.push(("account".into(), Json::String(account.id)));
    receipt.push(("adoption".into(), provenance));
    Ok(Json::Object(receipt))
}

pub(crate) fn normalize_metadata(value: &Json) -> Result<Json, Error> {
    let Json::Object(fields) = value else {
        return Err(Error::Invalid("project metadata must be an object".into()));
    };
    if fields.iter().any(|(name, _)| name != "name" && name != "targets")
        || fields.iter().filter(|(name, _)| name == "name").count() != 1
        || fields.iter().filter(|(name, _)| name == "targets").count() > 1
    {
        return Err(Error::Invalid("project metadata accepts only name and optional targets".into()));
    }
    let Some(Json::String(name)) = value.get("name") else {
        return Err(Error::Invalid("project name must be text".into()));
    };
    if name.trim().is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
        return Err(Error::Invalid("project name must be 1 to 256 visible bytes".into()));
    }
    let mut normalized = vec![("name".into(), Json::String(name.clone()))];
    if let Some(targets) = value.get("targets") {
        let targets = Targets::from_json(targets)
            .map_err(|_| Error::Invalid("invalid project publish targets".into()))?;
        normalized.push(("targets".into(), targets.to_json()));
    }
    let value = Json::Object(normalized);
    if value.to_text().len() > 4096 {
        return Err(Error::Invalid("project metadata exceeds its size limit".into()));
    }
    Ok(value)
}

fn optional_record(path: &Path) -> Result<Option<Vec<u8>>, Error> {
    match storage::read(path, 4096) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(Error::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

struct Pending(PathBuf);

impl Drop for Pending {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn ordinary_directory(path: &Path) -> Result<(), Error> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(Error::Invalid("adoption needs ordinary directories without symlinks".into()));
    }
    Ok(())
}

#[derive(PartialEq, Eq)]
struct Snapshot {
    files: Files,
    directories: BTreeSet<String>,
}

fn snapshot(root: &Path) -> Result<Snapshot, Error> {
    ordinary_directory(root)?;
    match fs::symlink_metadata(root.join("pending-create.json")) {
        Ok(_) => return Err(Error::Invalid("source has an unfinished store creation".into())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let mut files = Files::new();
    let mut directories = BTreeSet::new();
    let mut total = "desen.package".len() + "history".len();
    let mut entries = 0usize;
    let mut pending = vec!["desen.package".to_owned(), "history".to_owned()];
    while let Some(relative) = pending.pop() {
        desen_store::validate_path(&relative)?;
        let path = root.join(&relative);
        let metadata = fs::symlink_metadata(&path)?;
        entries += 1;
        if entries > 1_000_000 {
            return Err(Error::Invalid("adoption has too many entries".into()));
        }
        if total > desen_store::MAX_TOTAL_BYTES {
            return Err(Error::Invalid("adoption exceeds the store size limit".into()));
        }
        if metadata.is_dir() && !metadata.file_type().is_symlink() {
            directories.insert(relative.clone());
            for entry in fs::read_dir(&path)? {
                let entry = entry?;
                let name = entry
                    .file_name()
                    .into_string()
                    .map_err(|_| Error::Invalid("adoption paths must be UTF-8".into()))?;
                let child = format!("{relative}/{name}");
                total = total.saturating_add(child.len());
                if total > desen_store::MAX_TOTAL_BYTES {
                    return Err(Error::Invalid("adoption exceeds the store size limit".into()));
                }
                pending.push(child);
                if pending.len().saturating_add(entries) > 1_000_000 {
                    return Err(Error::Invalid("adoption has too many entries".into()));
                }
            }
        } else if metadata.is_file() && !metadata.file_type().is_symlink() {
            let limit = desen_store::MAX_TOTAL_BYTES.saturating_sub(total).min(desen_store::MAX_FILE_BYTES);
            let bytes = source_file(&path, limit)?;
            total = total.saturating_add(bytes.len());
            if total > desen_store::MAX_TOTAL_BYTES {
                return Err(Error::Invalid("adoption exceeds the store size limit".into()));
            }
            files.insert(relative, bytes);
        } else {
            return Err(Error::Invalid("adoption refuses symlinks and special files".into()));
        }
    }
    Ok(Snapshot { files, directories })
}

pub(crate) fn source_file(path: &Path, limit: usize) -> Result<Vec<u8>, Error> {
    let mut options = OpenOptions::new();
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
    if !metadata.is_file() || metadata.len() > limit as u64 {
        return Err(Error::Invalid("adoption needs bounded ordinary files".into()));
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(Error::Invalid("adoption file exceeds its size limit".into()));
    }
    Ok(bytes)
}

fn snapshot_digest(snapshot: &Snapshot) -> String {
    let mut hasher = sha256::Sha256::new();
    hasher.update(b"desen-project-adoption-v1\0");
    for path in &snapshot.directories {
        hasher.update(b"directory\0");
        hasher.update(&(path.len() as u64).to_be_bytes());
        hasher.update(path.as_bytes());
    }
    for (path, bytes) in &snapshot.files {
        hasher.update(b"file\0");
        hasher.update(&(path.len() as u64).to_be_bytes());
        hasher.update(path.as_bytes());
        hasher.update(&(bytes.len() as u64).to_be_bytes());
        hasher.update(bytes);
    }
    sha256::to_hex(&hasher.finish())
}

fn validate_history(files: &Files) -> Result<Index, Error> {
    let index = Index::from_json(
        files
            .get("history/index.json")
            .ok_or_else(|| Error::Invalid("source has no history index".into()))?,
    )?;
    if index.prefix != "desen.package" {
        return Err(Error::Invalid("account projects require the desen.package source folder".into()));
    }
    for (path, bytes) in files.iter().filter(|(path, _)| path.starts_with("history/")) {
        let relative = &path["history/".len()..];
        if relative.split('/').any(|part| part.starts_with('.')) || relative == "index.json" {
            continue;
        }
        if let Some(hash) = relative.strip_prefix("objects/") {
            if hash.len() != 64 || hash.contains('/') || storage::digest(bytes) != hash {
                return Err(Error::Invalid("history object failed its hash check".into()));
            }
        } else if let Some(name) = relative.strip_prefix("revisions/") {
            let revision = Revision::from_json(bytes)?;
            if name != format!("{}.json", revision.id) || revision.prefix != index.prefix {
                return Err(Error::Invalid("history revision path or prefix disagrees".into()));
            }
            if let Some(parent) = &revision.parent
                && !files.contains_key(&format!("history/revisions/{parent}.json"))
            {
                return Err(Error::Invalid("history revision has no parent record".into()));
            }
            validate_snapshot_limits(files, &revision)?;
        } else {
            return Err(Error::Invalid("history contains an unknown visible file".into()));
        }
    }
    Ok(index)
}

fn validate_snapshot_limits(objects: &Files, revision: &Revision) -> Result<(), Error> {
    if revision.files.len() > MAX_PROJECT_FILES {
        return Err(Error::Invalid("history revision exceeds the App file count limit".into()));
    }
    let mut total = 0usize;
    let mut files = Files::new();
    for (path, hash) in &revision.files {
        let bytes = objects
            .get(&format!("history/objects/{hash}"))
            .ok_or_else(|| Error::Invalid("history revision has no file object".into()))?;
        total = total.saturating_add(path.len()).saturating_add(bytes.len());
        if path.len() > 4096 || total > MAX_PROJECT_BYTES {
            return Err(Error::Invalid("history revision exceeds the App snapshot limit".into()));
        }
        files.insert(path.clone(), bytes.clone());
    }
    ensure_snapshot_size(&files)
        .map_err(|_| Error::Invalid("history revision exceeds the App response limit".into()))
}

fn write_snapshot(root: &Path, snapshot: &Snapshot) -> Result<(), Error> {
    for relative in &snapshot.directories {
        let mut directory = root.to_owned();
        for component in relative.split('/') {
            directory.push(component);
            storage::directory(&directory)?;
        }
    }
    for (relative, bytes) in &snapshot.files {
        storage::create_file(&root.join(relative), bytes)?;
    }
    Ok(())
}
