use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use desen_core::base::{
    json::{self, Json},
    sha256,
};

use crate::Error;

pub fn root(path: &Path) -> Result<PathBuf, Error> {
    directory(path)?;
    Ok(fs::canonicalize(path)?)
}

pub fn directory(path: &Path) -> Result<(), Error> {
    match new_directory(path) {
        Ok(()) => Ok(()),
        Err(Error::Io(error)) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            existing_directory(path)
        }
        Err(error) => Err(error),
    }
}

pub fn new_directory(path: &Path) -> Result<(), Error> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)?;
    sync_parent(path)?;
    existing_directory(path)
}

pub fn existing_directory(path: &Path) -> Result<(), Error> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(Error::Invalid("service directories must be ordinary private directories".into()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(Error::Invalid("service directories must not grant group or other access".into()));
        }
    }
    Ok(())
}

fn options() -> OpenOptions {
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
        #[cfg(target_os = "macos")]
        options.custom_flags(0x100 | 0x4);
        #[cfg(target_os = "linux")]
        options.custom_flags(0x20000 | 0x800);
    }
    options
}

pub fn read(path: &Path, limit: usize) -> Result<Vec<u8>, Error> {
    let file = options().read(true).open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > limit as u64 {
        return Err(Error::Invalid("service file is not a bounded regular file".into()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(Error::Invalid("service files must not grant group or other access".into()));
        }
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(Error::Invalid("service file exceeds its size limit".into()));
    }
    Ok(bytes)
}

/// A fully flushed record becomes visible in one link operation. Existing
/// records cannot be replaced by a concurrent provisioning process.
pub fn create_file(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let temporary = pending_file(path, bytes)?;
    let result = fs::hard_link(&temporary, path);
    let _ = fs::remove_file(&temporary);
    result.map_err(|error| {
        if error.kind() == std::io::ErrorKind::AlreadyExists { Error::Conflict } else { error.into() }
    })?;
    sync_parent(path)
}

/// The caller holds the record's update lock. Validate the existing private
/// file before atomically replacing it with a fully flushed private record.
pub fn replace_file(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    read(path, 4096)?;
    let temporary = pending_file(path, bytes)?;
    let result = fs::rename(&temporary, path);
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result?;
    sync_parent(path)
}

fn pending_file(path: &Path, bytes: &[u8]) -> Result<PathBuf, Error> {
    let parent = path.parent().ok_or_else(|| Error::Invalid("record needs a parent directory".into()))?;
    existing_directory(parent)?;
    let temporary = parent.join(format!(".pending-{}", random_identifier()?));
    let mut file = options().write(true).create_new(true).open(&temporary)?;
    let write = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(error) = write {
        let _ = fs::remove_file(&temporary);
        return Err(error.into());
    }
    Ok(temporary)
}

fn sync_parent(path: &Path) -> Result<(), Error> {
    let parent = path.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."));
    File::open(parent)?.sync_all()?;
    Ok(())
}

pub fn random<const N: usize>() -> Result<[u8; N], Error> {
    use argon2::password_hash::rand_core::{OsRng, RngCore};
    let mut bytes = [0; N];
    OsRng
        .try_fill_bytes(&mut bytes)
        .map_err(|_| Error::Invalid("operating-system randomness is unavailable".into()))?;
    Ok(bytes)
}

pub fn random_identifier() -> Result<String, Error> {
    Ok(hex(&random::<16>()?))
}

pub fn identifier(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub fn hex(bytes: &[u8]) -> String {
    const HEX: &[u8] = b"0123456789abcdef";
    bytes
        .iter()
        .flat_map(|byte| [char::from(HEX[usize::from(byte >> 4)]), char::from(HEX[usize::from(byte & 15)])])
        .collect()
}

pub fn digest(bytes: &[u8]) -> String {
    sha256::to_hex(&sha256::sha256(bytes))
}

pub fn parse(bytes: &[u8]) -> Result<Json, Error> {
    let text = std::str::from_utf8(bytes).map_err(|_| Error::Invalid("JSON must be UTF-8".into()))?;
    let value = json::parse_with_depth(text, 32).map_err(|error| Error::Invalid(error.to_string()))?;
    let mut pending = vec![&value];
    while let Some(value) = pending.pop() {
        match value {
            Json::Object(fields) => {
                let mut names = BTreeSet::new();
                for (name, value) in fields {
                    if !names.insert(name) {
                        return Err(Error::Invalid("JSON field repeats".into()));
                    }
                    pending.push(value);
                }
            }
            Json::Array(items) => pending.extend(items),
            _ => {}
        }
    }
    Ok(value)
}
