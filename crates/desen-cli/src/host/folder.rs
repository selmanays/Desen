//! The package folder of the IDE host (09 §11 item 9). It is read as every
//! reader reads it: hidden entries are skipped (02 §2.1) and no symbolic
//! link is followed (`archive::read_folder`). A save writes only the files
//! its change set changes and touches nothing else (08 §8.10 items 8-9),
//! and it never overwrites or removes content it did not expect.
//!
//! Each new file is staged and synced in a hidden directory beside the
//! package, outside it, which only its owner may enter (0700); a staged
//! file is the owner's alone (0600) until its step gives it the permission
//! bits of the file it replaces, or those a new file gets. Then, removals
//! first, each step reads its target again right before it: a file to
//! replace or remove must still have the bytes the host holds, and a file
//! to add must not exist. A replaced file and its staged file exchange
//! their names in one step (the platform's `RENAME_SWAP` or
//! `RENAME_EXCHANGE`), so its path never lacks a whole file; the file the
//! exchange displaced into the staging directory must be the one just
//! read, by inode and bytes, or the two are exchanged back at once. A
//! removed file is moved into the staging directory, and the file moved
//! must be the one just read; otherwise it goes back, only where no file
//! is. A new file is linked in only where no file is (`link` refuses an
//! existing name), never renamed over one. A step that finds its target
//! otherwise refuses the save as stale, naming the path.
//!
//! After the last step every directory whose entries the save changed is
//! synced, the one each new directory is in and the staging directory
//! included; one that cannot be synced fails the save. Then, before any
//! original it moved out is released, the save is verified against the
//! disk as a whole: read again, the folder must hold exactly the files the
//! save leaves (the end bytes at each changed path, nothing at a removed
//! one, the bytes the host holds everywhere else, no entry the host never
//! follows), and each file the save placed must still be the one it
//! placed, by inode and bytes. The host then judges the folder as read, as
//! it opens a folder at start. Last, the release reads each original in
//! the staging directory, all of them before any goes: each must still
//! have the bytes the host holds, for another editor may have written it
//! in place, through a descriptor it opened before the save moved it. A
//! file that changed after its step, even one whose own step and every
//! later one succeeded, refuses the save as stale; so do the host's
//! refusal and an original the release finds changed. After that read the
//! release reads nothing again: it removes what the save staged, and an
//! entry it cannot remove is kept and named, never lost.
//!
//! A stale step, a stale or refused final set, a changed original, a
//! directory that cannot be synced or an I/O error stops the save: it puts
//! back each completed step whose target is still exactly the file the
//! save placed there, by inode and bytes, a replaced file by exchanging
//! the two names again; a target that changed since is left alone. A
//! changed original that goes back takes its path again with the bytes it
//! was given. When a file an exchange displaced is not the one expected
//! and the two cannot be exchanged back, both stay where they are and the
//! save names them. The staging directory of a stopped save is removed
//! only once it holds nothing but files the save made or the originals it
//! replaced, each still as the host holds it; anything else stays there,
//! and the save names it. A host that finds such a directory beside the
//! package when it starts, one a stopped save left, does not start
//! ([`leftovers`]).
//!
//! The exchange is the library's own safe wrapper of the platform call
//! (`distribution::filesystem`); this binary has no unsafe code. Inodes,
//! links and the exchange are Unix's; elsewhere, and where the filesystem
//! cannot link a file or exchange two names, a save refuses before it
//! changes anything.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use desen_cli::distribution::filesystem;
use desen_core::base::archive::{self, FolderError};

/// A folder's regular files by `/`-separated relative path.
pub type Files = BTreeMap<String, Vec<u8>>;

/// A package folder as the host reads it.
pub struct Folder {
    /// Its regular files, hidden ones skipped.
    pub files: Files,
    /// Its entries that are neither a regular file nor a directory, such
    /// as symbolic links and devices, by path. None is followed or read.
    pub not_regular: Vec<String>,
}

/// Why a folder could not be read.
pub enum Unreadable {
    /// The folder itself, such as one the process may not list.
    Folder(String),
    /// An entry inside it.
    Entry(String),
}

impl Unreadable {
    pub fn message(&self) -> &str {
        match self {
            Unreadable::Folder(message) | Unreadable::Entry(message) => message,
        }
    }
}

/// Reads the folder `root`, a canonical path.
pub fn read(root: &Path) -> Result<Folder, Unreadable> {
    let folder = archive::read_folder(root).map_err(|error| match error {
        FolderError::Io { path, message } if path == root => Unreadable::Folder(message),
        FolderError::Io { path, message } => {
            Unreadable::Entry(format!("{}: {message}", relative(root, &path)))
        }
        FolderError::NameNotUtf8 { path } => {
            Unreadable::Entry(format!("{}: name is not UTF-8", relative(root, &path)))
        }
        other => Unreadable::Entry(other.to_string()),
    })?;
    Ok(Folder {
        files: folder.files.into_iter().map(|entry| (entry.path, entry.bytes)).collect(),
        not_regular: folder.not_regular,
    })
}

/// How the folder `now` differs from the files `before`, by path: a file
/// added, removed or changed, and an entry the host never follows, which
/// is added or has taken a file's place.
pub fn differences(before: &Files, now: &Folder) -> Vec<(String, &'static str)> {
    let paths: BTreeSet<&String> = before.keys().chain(now.files.keys()).chain(&now.not_regular).collect();
    paths
        .into_iter()
        .filter_map(|path| {
            let irregular = now.not_regular.contains(path);
            let change = match (before.get(path), now.files.get(path)) {
                (None, _) if irregular => "added",
                (Some(_), _) if irregular => "changed",
                (None, Some(_)) => "added",
                (Some(_), None) => "removed",
                (Some(old), Some(new)) if old != new => "changed",
                _ => return None,
            };
            Some((path.clone(), change))
        })
        .collect()
}

/// A relative path a save may write: plain components, none hidden
/// (02 §2.1), and no separator or drive mark of another system.
pub fn safe_path(path: &str) -> bool {
    archive::is_valid_path(path) && !path.contains(['\\', ':']) && !path.chars().any(char::is_control)
}

/// One file a save changes: its end bytes, or `None` when it is removed.
pub struct Change {
    pub path: String,
    pub after: Option<Vec<u8>>,
}

/// Why a write did not happen or did not complete.
pub enum Failure<E> {
    /// The check before the first change in the folder refused; nothing
    /// in the package changed.
    Refused(E),
    /// A target was not as the host holds it right before its step, or the
    /// folder after the last step did not hold exactly the files the save
    /// leaves: the path and how it differs, `added`, `removed` or
    /// `changed`, and what putting back the completed steps did.
    Stale { path: String, change: &'static str, report: String },
    /// The folder held exactly the files the save leaves, and the host's
    /// judgment of it refused: that refusal, and what putting back the
    /// completed steps did.
    Unopened { refusal: E, report: String },
    /// An I/O error, such as a directory that cannot be synced, with what
    /// was put back.
    Failed(String),
}

/// [`save`] that judges nothing after the last step and observes no step:
/// the form the tests write with.
#[cfg(test)]
pub fn write<E>(
    root: &Path,
    held: &Files,
    changes: &[Change],
    check: impl FnOnce() -> Result<(), E>,
) -> Result<Vec<String>, Failure<E>> {
    write_observed(root, held, changes, check, |_| {})
}

/// [`save`] that judges nothing after the last step.
#[cfg(test)]
pub fn write_observed<E>(
    root: &Path,
    held: &Files,
    changes: &[Change],
    check: impl FnOnce() -> Result<(), E>,
    before: impl FnMut(&str),
) -> Result<Vec<String>, Failure<E>> {
    save(root, held, changes, check, |_| Ok(()), before)
}

/// [`write_observed`] that reads the folder after the last step with
/// `reread`.
#[cfg(test)]
pub fn write_rereading<E>(
    root: &Path,
    held: &Files,
    changes: &[Change],
    before: impl FnMut(&str),
    mut reread: impl FnMut(&Path) -> Result<Folder, Unreadable>,
) -> Result<Vec<String>, Failure<E>> {
    let disk = Disk {
        reread: &mut reread,
        exchange: &mut filesystem::exchange,
        sync: &mut sync_directory,
        releasing: &mut || {},
    };
    saved(root, held, changes, || Ok(()), |_| Ok(()), before, disk)
}

/// [`write_observed`] that exchanges two names with `exchange`.
#[cfg(test)]
pub fn write_exchanging<E>(
    root: &Path,
    held: &Files,
    changes: &[Change],
    before: impl FnMut(&str),
    mut exchange: impl FnMut(&Path, &Path) -> Result<(), String>,
) -> Result<Vec<String>, Failure<E>> {
    let disk =
        Disk { reread: &mut read, exchange: &mut exchange, sync: &mut sync_directory, releasing: &mut || {} };
    saved(root, held, changes, || Ok(()), |_| Ok(()), before, disk)
}

/// [`write`] that syncs each directory with `sync`.
#[cfg(test)]
pub fn write_syncing<E>(
    root: &Path,
    held: &Files,
    changes: &[Change],
    mut sync: impl FnMut(&Path) -> std::io::Result<()>,
) -> Result<Vec<String>, Failure<E>> {
    let disk = Disk {
        reread: &mut read,
        exchange: &mut filesystem::exchange,
        sync: &mut sync,
        releasing: &mut || {},
    };
    saved(root, held, changes, || Ok(()), |_| Ok(()), |_| {}, disk)
}

/// [`save_releasing`] that observes no release.
#[cfg(test)]
pub fn save<E>(
    root: &Path,
    held: &Files,
    changes: &[Change],
    check: impl FnOnce() -> Result<(), E>,
    opens: impl FnOnce(&Folder) -> Result<(), E>,
    before: impl FnMut(&str),
) -> Result<Vec<String>, Failure<E>> {
    save_releasing(root, held, changes, check, opens, before, || {})
}

/// Writes `changes`, each a [`safe_path`], into the package folder `root`
/// (canonical), whose files the host holds as `held`. `check` runs once
/// the new files are staged and synced, right before the first change in
/// the folder; its refusal changes nothing there. Removals come first, so
/// that a file a change set renames in letter case only is never removed
/// after it was written. `before` is called with each change's path right
/// before its step reads the target again, and `releasing` once right
/// before the save releases what it staged.
///
/// After the last step, while every original stays in the staging
/// directory, each directory whose entries the save changed is synced;
/// then the folder must hold exactly the files the save leaves, each file
/// it placed still the one it placed; then `opens` judges the folder as
/// read; then the release's own read finds each original still with the
/// bytes the host holds, all before any goes. Each refusal, and a
/// directory that cannot be synced, puts back the steps that are still the
/// save's own. The result names what the staging directory kept of a
/// completed save: what it could not remove, normally nothing.
pub fn save_releasing<E>(
    root: &Path,
    held: &Files,
    changes: &[Change],
    check: impl FnOnce() -> Result<(), E>,
    opens: impl FnOnce(&Folder) -> Result<(), E>,
    before: impl FnMut(&str),
    mut releasing: impl FnMut(),
) -> Result<Vec<String>, Failure<E>> {
    let disk = Disk {
        reread: &mut read,
        exchange: &mut filesystem::exchange,
        sync: &mut sync_directory,
        releasing: &mut releasing,
    };
    saved(root, held, changes, check, opens, before, disk)
}

/// The disk operations of a save past its staging, the filesystem's own
/// unless a test replaces one: reading the folder again after the last
/// step, exchanging two names in one step, and syncing a directory; and
/// what is called right before the save releases what it staged.
struct Disk<'f> {
    reread: &'f mut dyn FnMut(&Path) -> Result<Folder, Unreadable>,
    exchange: &'f mut dyn FnMut(&Path, &Path) -> Result<(), String>,
    sync: &'f mut dyn FnMut(&Path) -> std::io::Result<()>,
    releasing: &'f mut dyn FnMut(),
}

/// [`save_releasing`] with the disk operations `disk`.
fn saved<E>(
    root: &Path,
    held: &Files,
    changes: &[Change],
    check: impl FnOnce() -> Result<(), E>,
    opens: impl FnOnce(&Folder) -> Result<(), E>,
    mut before: impl FnMut(&str),
    disk: Disk<'_>,
) -> Result<Vec<String>, Failure<E>> {
    let Disk { reread, exchange, sync, releasing } = disk;
    let parent = root
        .parent()
        .ok_or_else(|| Failure::Failed("the package folder has no parent directory".to_string()))?;
    let staging = staging_directory(parent, root).map_err(|error| {
        Failure::Failed(format!("cannot make a staging directory beside the package: {error}"))
    })?;
    let mut save = Save { root, staging, held, entries: Vec::new(), done: Vec::new(), exchange };
    let staged = match save.stage(changes) {
        Ok(staged) => staged,
        Err(message) => {
            let kept = save.finish();
            return Err(Failure::Failed(format!(
                "{message}; nothing in the package changed{}",
                listed(&kept)
            )));
        }
    };
    if let Err(refusal) = check() {
        save.finish();
        return Err(Failure::Refused(refusal));
    }
    let removals = changes.iter().zip(&staged).filter(|(change, _)| change.after.is_none());
    let writes = changes.iter().zip(&staged).filter(|(change, _)| change.after.is_some());
    for (index, (change, staged)) in removals.chain(writes).enumerate() {
        before(&change.path);
        if let Err(halt) = save.step(change, staged, index) {
            let report = save.stop();
            return Err(match halt {
                Halt::Stale(how) => Failure::Stale { path: change.path.clone(), change: how, report },
                Halt::Failed(error) => {
                    Failure::Failed(format!("cannot write {}: {error}{report}", change.path))
                }
            });
        }
    }
    // The steps are made durable before anything is judged: a directory
    // that cannot be synced is a write that did not complete.
    for directory in save.directories() {
        if let Err(error) = sync(&directory) {
            let name = save.directory_name(&directory);
            return Err(Failure::Failed(format!("cannot sync {name}: {error}{}", save.stop())));
        }
    }
    // The complete final set, against the disk, before any original goes,
    // and the host's judgment of it; then the originals themselves, by the
    // release's own read right before they go.
    let folder = match save.settled(changes, reread) {
        Ok(folder) => folder,
        Err(unsettled) => return Err(save.halted(unsettled)),
    };
    if let Err(refusal) = opens(&folder) {
        return Err(Failure::Unopened { refusal, report: save.stop() });
    }
    releasing();
    save.release()
}

/// Syncs the directory `directory`, so that the entries a save changed in
/// it last.
fn sync_directory(directory: &Path) -> std::io::Result<()> {
    File::open(directory).and_then(|directory| directory.sync_all())
}

/// A file's identity: its device and inode.
type Identity = (u64, u64);

#[cfg(unix)]
fn identity(metadata: &fs::Metadata) -> Option<Identity> {
    use std::os::unix::fs::MetadataExt;
    Some((metadata.dev(), metadata.ino()))
}

#[cfg(not(unix))]
fn identity(_: &fs::Metadata) -> Option<Identity> {
    None
}

/// What a step found at a path.
enum Found {
    /// A regular file with the expected bytes, and its identity.
    Same(Identity),
    /// Something else: other bytes, another kind of entry.
    Other,
    /// Nothing.
    Absent,
}

/// What is at `path`, held to the regular file `bytes`; it is read through
/// the very inode the path names, without following a link.
fn found(path: &Path, bytes: &[u8]) -> std::io::Result<Found> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Found::Absent),
        Err(error) => return Err(error),
    };
    let Some(seen) = identity(&metadata).filter(|_| metadata.is_file()) else { return Ok(Found::Other) };
    if metadata.len() != bytes.len() as u64 {
        return Ok(Found::Other);
    }
    let mut file = File::open(path)?;
    if identity(&file.metadata()?) != Some(seen) {
        return Ok(Found::Other);
    }
    let mut read = Vec::with_capacity(bytes.len());
    file.read_to_end(&mut read)?;
    Ok(if read == bytes { Found::Same(seen) } else { Found::Other })
}

/// Why a step stopped the save.
enum Halt {
    /// Its target was not as the host holds it.
    Stale(&'static str),
    Failed(std::io::Error),
}

impl From<std::io::Error> for Halt {
    fn from(error: std::io::Error) -> Halt {
        Halt::Failed(error)
    }
}

/// What exchanging a staged name with its target did.
enum Swapped {
    /// The two names were exchanged, and the file displaced is the one
    /// expected.
    Exchanged,
    /// The file displaced was not the one expected, so the two names were
    /// exchanged back: each holds what it held before.
    Back(Halt),
    /// The file displaced was not the one expected, and exchanging back
    /// failed with this error: the target holds the file that was at the
    /// staged name, and the staged name holds the file displaced.
    Stuck(Halt, String),
    /// The exchange failed with this error and changed nothing.
    Failed(String),
}

/// Why the folder after the last step does not hold what the save leaves.
enum Unsettled {
    /// The first path that differs, and how.
    Stale(String, &'static str),
    /// What kept the folder or a file from being read.
    Failed(String),
}

/// A staged change: its new file, that file's identity when it has one,
/// and the permission bits its step gives it.
struct Staged {
    file: PathBuf,
    placed: Option<Identity>,
    permissions: Option<Permissions>,
}

/// What an entry this save made in the staging directory holds.
enum Holds {
    /// A file this save made: a staged new file, or a file it placed and
    /// took back. It is discarded.
    Own,
    /// The original of `path` the host holds, with its identity, moved or
    /// exchanged out of the package by a completed step: discarded only
    /// while it still has those bytes.
    Original(String, Identity),
    /// A second name of a file that is back in the package: discarded.
    Restored,
    /// A file that did not go back: an original a stopped save could not
    /// put back, or a file that was not the host's. Kept.
    Kept,
}

/// A completed step, as it is put back.
enum Done<'a> {
    /// A file moved out of the package to `backup`.
    Removed { path: &'a str, backup: PathBuf },
    /// A directory made for a new file.
    Directory(PathBuf),
    /// A new file this save placed.
    Added { path: &'a str, placed: Identity, bytes: &'a [u8] },
    /// A file replaced by the one this save placed, their names exchanged:
    /// the old one is at `backup`, the staged file's former name.
    Replaced { path: &'a str, backup: PathBuf, placed: Identity, bytes: &'a [u8] },
    /// This save's file at `path`, exchanged with a file that was not the
    /// one its step read and that could not be exchanged back (`error`):
    /// that file is at `displaced`. Both stay where they are.
    Displaced { path: &'a str, displaced: PathBuf, error: String },
}

/// One save in progress.
struct Save<'a, 'f> {
    root: &'a Path,
    staging: PathBuf,
    held: &'a Files,
    /// The entries this save made in the staging directory.
    entries: Vec<(PathBuf, Holds)>,
    done: Vec<Done<'a>>,
    /// Exchanges two names in one step.
    exchange: &'f mut dyn FnMut(&Path, &Path) -> Result<(), String>,
}

impl<'a> Save<'a, '_> {
    /// Writes and syncs each new file in the staging directory, the
    /// owner's alone, noting the permission bits its step gives it: those
    /// of the file it will replace, or those a new file gets, which the
    /// first file made here shows. Then it syncs the directory. It refuses
    /// where a step could not keep what it moves or replace a file whole:
    /// on a system without inodes, or where the staging directory is on
    /// another filesystem than the package, cannot link a file or cannot
    /// exchange two names.
    fn stage(&mut self, changes: &[Change]) -> Result<Vec<Staged>, String> {
        let metadata = |path: &Path| fs::metadata(path).ok().as_ref().and_then(identity);
        match (metadata(self.root), metadata(&self.staging)) {
            (Some((package, _)), Some((staging, _))) if package == staging => {}
            (Some(_), Some(_)) => {
                return Err("the package folder is on another filesystem than the folder it is in, so a save cannot move its files aside".to_string());
            }
            _ => {
                return Err("this system gives files no inode, which a save needs to keep concurrent edits"
                    .to_string());
            }
        }
        let probe = self.staging.join("link");
        let stage_error = |error: std::io::Error| format!("cannot stage a file: {error}");
        new_file(&probe, b"", false).map_err(stage_error)?;
        self.entries.push((probe.clone(), Holds::Own));
        let fresh = fs::symlink_metadata(&probe).map_err(stage_error)?.permissions();
        #[cfg(unix)]
        fs::set_permissions(&probe, std::os::unix::fs::PermissionsExt::from_mode(0o600))
            .map_err(stage_error)?;
        let linked = self.staging.join("linked");
        fs::hard_link(&probe, &linked).map_err(|error| {
            format!(
                "this filesystem cannot link a file, which a save needs to keep concurrent edits: {error}"
            )
        })?;
        self.entries.push((linked, Holds::Own));
        let exchanged = self.staging.join("exchanged");
        new_file(&exchanged, b"", true).map_err(stage_error)?;
        self.entries.push((exchanged.clone(), Holds::Own));
        (self.exchange)(&exchanged, &probe).map_err(|error| {
            format!("this filesystem cannot exchange two names in one step, which a save needs to replace a file whole: {error}")
        })?;
        let mut staged = Vec::new();
        for (index, change) in changes.iter().enumerate() {
            let file = self.staging.join(index.to_string());
            let (mut placed, mut permissions) = (None, None);
            if let Some(bytes) = &change.after {
                new_file(&file, bytes, true)
                    .map_err(|error| format!("cannot stage {}: {error}", change.path))?;
                self.entries.push((file.clone(), Holds::Own));
                placed = fs::symlink_metadata(&file).ok().as_ref().and_then(identity);
                permissions = Some(match fs::symlink_metadata(self.root.join(&change.path)) {
                    Ok(metadata) if metadata.is_file() => metadata.permissions(),
                    _ => fresh.clone(),
                });
            }
            staged.push(Staged { file, placed, permissions });
        }
        sync_directory(&self.staging)
            .map_err(|error| format!("cannot sync the staging directory: {error}"))?;
        Ok(staged)
    }

    /// Makes one change in the folder, after reading its target again, and
    /// records it.
    fn step(&mut self, change: &'a Change, staged: &Staged, index: usize) -> Result<(), Halt> {
        let path = change.path.as_str();
        let target = self.root.join(path);
        self.directory(path, change.after.is_some())?;
        // Still in the staging directory, the new file takes the bits it
        // is placed with.
        if let Some(permissions) = &staged.permissions {
            fs::set_permissions(&staged.file, permissions.clone())?;
        }
        let Some(held) = self.held.get(path) else {
            // A new file: no file may be at its path, and none is replaced.
            let (Some(bytes), Some(placed)) = (&change.after, staged.placed) else {
                return Err(Halt::Failed(std::io::Error::other("its new file is not staged")));
            };
            if !matches!(found(&target, bytes)?, Found::Absent) {
                return Err(Halt::Stale("added"));
            }
            return match fs::hard_link(&staged.file, &target) {
                Ok(()) => {
                    self.done.push(Done::Added { path, placed, bytes });
                    Ok(())
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => Err(Halt::Stale("added")),
                Err(error) => Err(Halt::Failed(error)),
            };
        };
        let seen = match found(&target, held)? {
            Found::Same(seen) => seen,
            Found::Other => return Err(Halt::Stale("changed")),
            Found::Absent => return Err(Halt::Stale("removed")),
        };
        let (Some(bytes), Some(placed)) = (&change.after, staged.placed) else {
            // A removal moves the file out; it must be the one just read.
            let backup = self.staging.join(format!("moved-{index}"));
            fs::rename(&target, &backup)?;
            let moved = found(&backup, held);
            if !matches!(moved, Ok(Found::Same(moved)) if moved == seen) {
                // The file changed between the read and the move: it goes back.
                self.put_back(&backup, &target);
                return Err(moved.err().map_or(Halt::Stale("changed"), Halt::Failed));
            }
            self.entries.push((backup.clone(), Holds::Original(path.to_string(), seen)));
            self.done.push(Done::Removed { path, backup });
            return Ok(());
        };
        // A replace exchanges the names of the staged file and the target,
        // so the path never lacks a whole file; the file displaced must be
        // the one just read.
        match self.swap(&staged.file, &target, held, seen) {
            Swapped::Exchanged => {
                self.mark(&staged.file, Holds::Original(path.to_string(), seen));
                self.done.push(Done::Replaced { path, backup: staged.file.clone(), placed, bytes });
                Ok(())
            }
            Swapped::Back(halt) => {
                // The staged name holds the staged file again, unless that
                // changed too; then what it holds is kept.
                if !matches!(found(&staged.file, bytes), Ok(Found::Same(now)) if now == placed) {
                    self.keep(&staged.file);
                }
                Err(halt)
            }
            Swapped::Stuck(halt, error) => {
                self.keep(&staged.file);
                self.done.push(Done::Displaced { path, displaced: staged.file.clone(), error });
                Err(halt)
            }
            Swapped::Failed(error) => Err(match found(&target, held)? {
                Found::Same(_) => Halt::Failed(std::io::Error::other(error)),
                Found::Other => Halt::Stale("changed"),
                Found::Absent => Halt::Stale("removed"),
            }),
        }
    }

    /// Exchanges the names `staged`, in the staging directory, and `target`
    /// in one step, then reads the file displaced to `staged`: unless it is
    /// the regular file `identity` with `bytes`, the two names are
    /// exchanged back at once.
    fn swap(&mut self, staged: &Path, target: &Path, bytes: &[u8], identity: Identity) -> Swapped {
        if let Err(error) = (self.exchange)(staged, target) {
            return Swapped::Failed(error);
        }
        let displaced = found(staged, bytes);
        if matches!(displaced, Ok(Found::Same(now)) if now == identity) {
            return Swapped::Exchanged;
        }
        let halt = displaced.err().map_or(Halt::Stale("changed"), Halt::Failed);
        match (self.exchange)(staged, target) {
            Ok(()) => Swapped::Back(halt),
            Err(error) => Swapped::Stuck(halt, error),
        }
    }

    /// The folder after the last step, read again whole, when it holds
    /// exactly what this save leaves there: the end bytes at each changed
    /// path, nothing at a removed one, the bytes the host holds at every
    /// other path, and no entry the host never follows; and each file the
    /// save placed is still the one it placed, by identity and bytes. A
    /// removed path is judged by the folder's listing alone, so that a new
    /// file whose name differs from it in letter case only is not taken
    /// for it.
    fn settled(
        &self,
        changes: &[Change],
        reread: &mut dyn FnMut(&Path) -> Result<Folder, Unreadable>,
    ) -> Result<Folder, Unsettled> {
        let now = reread(self.root).map_err(|unreadable| {
            Unsettled::Failed(format!("cannot read the package folder again: {}", unreadable.message()))
        })?;
        let mut expected = self.held.clone();
        for change in changes {
            match &change.after {
                Some(bytes) => expected.insert(change.path.clone(), bytes.clone()),
                None => expected.remove(&change.path),
            };
        }
        if let Some((path, change)) = differences(&expected, &now).into_iter().next() {
            return Err(Unsettled::Stale(path, change));
        }
        for step in &self.done {
            let (Done::Added { path, placed, bytes } | Done::Replaced { path, placed, bytes, .. }) = step
            else {
                continue;
            };
            match found(&self.root.join(path), bytes) {
                Ok(Found::Same(now)) if now == *placed => {}
                Ok(Found::Absent) => return Err(Unsettled::Stale(path.to_string(), "removed")),
                Ok(_) => return Err(Unsettled::Stale(path.to_string(), "changed")),
                Err(error) => return Err(Unsettled::Failed(format!("cannot read {path} again: {error}"))),
            }
        }
        Ok(now)
    }

    /// Releases what a save whose final set and folder were judged staged.
    /// Its own read of the originals ([`Save::originals`]), every one read
    /// before any goes, is the last judgment: an original that no longer
    /// has the bytes the host holds is external content like any other,
    /// and the save is stopped ([`Save::halted`]), so the steps still its
    /// own are put back and the edited original takes its path again, and
    /// it is refused as stale, naming the path. Otherwise each entry the
    /// save made goes, with no other read; one that cannot be removed is
    /// kept, as is the directory then. The result names what was kept.
    fn release<E>(self) -> Result<Vec<String>, Failure<E>> {
        if let Err(unsettled) = self.originals() {
            return Err(self.halted(unsettled));
        }
        let mut kept = Vec::new();
        for (entry, holds) in &self.entries {
            if matches!(holds, Holds::Kept) || fs::remove_file(entry).is_err() {
                kept.push(entry.display().to_string());
            }
        }
        if fs::remove_dir(&self.staging).is_err() && kept.is_empty() {
            kept.push(self.staging.display().to_string());
        }
        Ok(kept)
    }

    /// Stops the save ([`Save::stop`]) over the final set or an original
    /// that is not as it leaves them, as the failure that is.
    fn halted<E>(self, unsettled: Unsettled) -> Failure<E> {
        match unsettled {
            Unsettled::Stale(path, change) => Failure::Stale { path, change, report: self.stop() },
            Unsettled::Failed(message) => Failure::Failed(format!("{message}{}", self.stop())),
        }
    }

    /// Refuses unless each original this save moved out still has the
    /// bytes the host holds, by identity and bytes: another editor may
    /// have written it in place, through a descriptor it opened before.
    fn originals(&self) -> Result<(), Unsettled> {
        for (entry, holds) in &self.entries {
            let Holds::Original(path, seen) = holds else { continue };
            let Some(bytes) = self.held.get(path) else { continue };
            match found(entry, bytes) {
                Ok(Found::Same(now)) if now == *seen => {}
                Ok(_) => return Err(Unsettled::Stale(path.clone(), "changed")),
                Err(error) => {
                    return Err(Unsettled::Failed(format!(
                        "cannot read the original of {path} again: {error}"
                    )));
                }
            }
        }
        Ok(())
    }

    /// The directories whose entries the completed steps changed: the
    /// directory of each file replaced, added or removed, the one each new
    /// directory is in, and the staging directory, which holds the
    /// originals.
    fn directories(&self) -> BTreeSet<PathBuf> {
        let mut directories = BTreeSet::from([self.staging.clone()]);
        for step in &self.done {
            let entry = match step {
                Done::Removed { path, .. }
                | Done::Added { path, .. }
                | Done::Replaced { path, .. }
                | Done::Displaced { path, .. } => self.root.join(path),
                Done::Directory(directory) => directory.clone(),
            };
            directories.extend(entry.parent().map(Path::to_path_buf));
        }
        directories
    }

    /// How a message names `directory`, one a save syncs.
    fn directory_name(&self, directory: &Path) -> String {
        match directory.strip_prefix(self.root) {
            Ok(inner) if inner.as_os_str().is_empty() => "the package folder".to_string(),
            Ok(inner) => format!("the directory {}", inner.display()),
            Err(_) => format!("the staging directory {}", directory.display()),
        }
    }

    /// Stops the save: puts back its steps ([`Save::undo`]), removes what
    /// it may of the staging directory ([`Save::finish`]), and says what
    /// both did.
    fn stop(mut self) -> String {
        let undone = self.undo();
        let kept = self.finish();
        format!("{}{}", undone.report(), listed(&kept))
    }

    /// Makes sure the directory of `path` is a directory of the package,
    /// making the missing ones of a new file and recording each. A link
    /// put in place of a directory never leads a step out of the package.
    fn directory(&mut self, path: &str, create: bool) -> std::io::Result<()> {
        let mut directory = self.root.to_path_buf();
        let components: Vec<&str> = path.split('/').collect();
        for component in &components[..components.len().saturating_sub(1)] {
            directory.push(component);
            match fs::symlink_metadata(&directory) {
                Ok(metadata) if metadata.is_dir() => {}
                Ok(_) => return Err(std::io::Error::other(format!("{component} is not a directory"))),
                Err(error) if create && error.kind() == ErrorKind::NotFound => {
                    fs::create_dir(&directory)?;
                    self.done.push(Done::Directory(directory.clone()));
                }
                Err(error) => return Err(error),
            }
        }
        if fs::canonicalize(&directory)? != directory {
            return Err(std::io::Error::other("its directory is no longer a directory of the package"));
        }
        Ok(())
    }

    /// Links the file at `moved` in the staging directory back to `target`,
    /// only where no file is now; whether it went back. Its staging name
    /// is then a second name of a file in the package; otherwise it stays
    /// and is kept.
    fn put_back(&mut self, moved: &Path, target: &Path) -> bool {
        let back = fs::hard_link(moved, target).is_ok();
        self.entries.push((moved.to_path_buf(), if back { Holds::Restored } else { Holds::Kept }));
        back
    }

    /// Moves the file at `path` into the staging directory when it is still
    /// exactly the file this save placed there, by identity and bytes;
    /// whether it did. Any other file is left where it is.
    fn take_back(
        &mut self,
        path: &str,
        placed: Identity,
        bytes: &[u8],
        index: usize,
    ) -> std::io::Result<bool> {
        let target = self.root.join(path);
        if !matches!(found(&target, bytes)?, Found::Same(now) if now == placed) {
            return Ok(false);
        }
        let taken = self.staging.join(format!("taken-{index}"));
        fs::rename(&target, &taken)?;
        let moved = found(&taken, bytes);
        if !matches!(moved, Ok(Found::Same(moved)) if moved == placed) {
            self.put_back(&taken, &target);
            return moved.map(|_| false);
        }
        self.entries.push((taken, Holds::Own));
        Ok(true)
    }

    /// Puts back each completed step, the last first, whose target is
    /// still as this save left it: a moved-out file is linked back where no
    /// file is, a new file is taken back, a directory made for it is
    /// removed when empty, and a replaced file's original and the file
    /// placed exchange their names again.
    fn undo(&mut self) -> Undone {
        let mut undone = Undone::default();
        let done = std::mem::take(&mut self.done);
        for (index, step) in done.into_iter().enumerate().rev() {
            match step {
                Done::Removed { path, backup } => {
                    if self.restore(path, &backup) {
                        undone.restored.push(path.to_string());
                    } else {
                        self.keep(&backup);
                        undone.left.push(format!(
                            "could not put back {path}, because a file is there now or it cannot be linked; its original is kept at {}",
                            backup.display()
                        ));
                    }
                }
                Done::Directory(directory) => {
                    if let Err(error) = fs::remove_dir(&directory) {
                        let name = relative(self.root, &directory);
                        undone.left.push(format!("could not remove the new directory {name} ({error})"));
                    }
                }
                Done::Added { path, placed, bytes } => match self.take_back(path, placed, bytes, index) {
                    Ok(true) => undone.removed.push(path.to_string()),
                    Ok(false) => {
                        undone.left.push(format!("left {path} as it is: it changed after this save wrote it"))
                    }
                    Err(error) => undone.left.push(format!("could not remove the new {path} ({error})")),
                },
                Done::Replaced { path, backup, placed, bytes } => {
                    let original = backup.display().to_string();
                    let target = self.root.join(path);
                    let changed = || {
                        format!(
                            "left {path} as it is: it changed after this save wrote it; its original is kept at {original}"
                        )
                    };
                    // Only the very file this save placed gives its name back.
                    let problem = match found(&target, bytes) {
                        Ok(Found::Same(now)) if now == placed => {
                            match self.swap(&backup, &target, bytes, placed) {
                                Swapped::Exchanged => {
                                    self.mark(&backup, Holds::Own);
                                    undone.restored.push(path.to_string());
                                    continue;
                                }
                                Swapped::Back(_) => changed(),
                                Swapped::Stuck(_, error) => format!(
                                    "{path} changed while its original went back ({error}): the original is at {path} again, and the file that was there is kept at {original}"
                                ),
                                Swapped::Failed(error) => {
                                    format!("could not restore {path} ({error}); its original is kept at {original}")
                                }
                            }
                        }
                        Ok(_) => changed(),
                        Err(error) => {
                            format!("could not restore {path} ({error}); its original is kept at {original}")
                        }
                    };
                    self.keep(&backup);
                    undone.left.push(problem);
                }
                Done::Displaced { path, displaced, error } => undone.left.push(format!(
                    "could not exchange back the file found at {path} ({error}): {path} holds this save's file, and the file found there is kept at {}",
                    displaced.display()
                )),
            }
        }
        undone
    }

    /// Links the original at `backup` back to `path`, only where no file is
    /// now; its staging name is then discarded.
    fn restore(&mut self, path: &str, backup: &Path) -> bool {
        if fs::hard_link(backup, self.root.join(path)).is_err() {
            return false;
        }
        self.mark(backup, Holds::Restored);
        true
    }

    /// Keeps the original at `backup` that a stopped save did not put back.
    fn keep(&mut self, backup: &Path) {
        self.mark(backup, Holds::Kept);
    }

    fn mark(&mut self, staged: &Path, now: Holds) {
        if let Some((_, holds)) = self.entries.iter_mut().find(|(entry, _)| entry == staged) {
            *holds = now;
        }
    }

    /// Removes each entry a stopped save made in the staging directory that
    /// it may discard, then the directory once it is empty; the paths it
    /// kept. An original goes only while it still has the bytes the host
    /// holds, by identity and bytes.
    fn finish(self) -> Vec<String> {
        let mut kept = Vec::new();
        for (entry, holds) in &self.entries {
            let discard = match holds {
                Holds::Own | Holds::Restored => true,
                Holds::Original(path, seen) => self
                    .held
                    .get(path)
                    .is_some_and(|bytes| matches!(found(entry, bytes), Ok(Found::Same(now)) if now == *seen)),
                Holds::Kept => false,
            };
            if !discard || fs::remove_file(entry).is_err() {
                kept.push(entry.display().to_string());
            }
        }
        if fs::remove_dir(&self.staging).is_err() && kept.is_empty() {
            kept.push(self.staging.display().to_string());
        }
        kept
    }
}

/// `; kept <paths>`, naming what the staging directory keeps, or nothing.
fn listed(kept: &[String]) -> String {
    if kept.is_empty() { String::new() } else { format!("; kept {}", kept.join(", ")) }
}

/// What putting back the steps of a stopped save did.
#[derive(Default)]
struct Undone {
    restored: Vec<String>,
    removed: Vec<String>,
    /// What was not put back, and why.
    left: Vec<String>,
}

impl Undone {
    fn report(&self) -> String {
        let mut report = String::new();
        if !self.restored.is_empty() {
            report.push_str(&format!("; restored {}", self.restored.join(", ")));
        }
        if !self.removed.is_empty() {
            report.push_str(&format!("; removed the new {}", self.removed.join(", ")));
        }
        for problem in &self.left {
            report.push_str(&format!("; {problem}"));
        }
        if self.left.is_empty() {
            let unchanged = if self.restored.is_empty() && self.removed.is_empty() {
                "; nothing in the package changed"
            } else {
                "; the package is as it was"
            };
            report.push_str(unchanged);
        }
        report
    }
}

static NEXT_STAGING: AtomicU64 = AtomicU64::new(0);

/// The start of the name of a staging directory of the package folder
/// `root`: `.<name>.save-`, then this process and a counter.
fn staging_prefix(root: &Path) -> String {
    let name = root.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    format!(".{name}.save-")
}

/// A new hidden directory in `parent`, named after the package folder
/// `root`, this process and a counter, which only its owner may enter.
fn staging_directory(parent: &Path, root: &Path) -> std::io::Result<PathBuf> {
    let prefix = staging_prefix(root);
    loop {
        let next = NEXT_STAGING.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!("{prefix}{}-{next}", std::process::id()));
        let mut directory = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut directory, 0o700);
        match directory.create(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
}

/// The staging directories of the package folder `root` that are in
/// `parent`, by path: what a save stopped part way, by a signal or a power
/// loss, left there with the originals it moved out. Every save of a
/// running host removes or names its own.
pub fn leftovers(parent: &Path, root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let prefix = staging_prefix(root);
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let mut found = Vec::new();
    for entry in fs::read_dir(parent)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(rest) = name.to_str().and_then(|name| name.strip_prefix(&prefix)) else { continue };
        if rest.split_once('-').is_some_and(|(process, count)| digits(process) && digits(count)) {
            found.push(entry.path());
        }
    }
    found.sort();
    Ok(found)
}

/// Writes `bytes` as the new file `path` and syncs it; the owner's alone
/// when `own`, otherwise with the bits a new file gets.
fn new_file(path: &Path, bytes: &[u8], own: bool) -> std::io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if own {
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    }
    #[cfg(not(unix))]
    let _ = own;
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().into_owned()
}
