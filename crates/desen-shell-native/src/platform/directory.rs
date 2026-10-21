//! Files below a picked directory stay anchored to its open descriptor.
//! Every descendant component is opened with O_NOFOLLOW, including the
//! final file, so replacement links cannot escape the user's selection.
//! Darwin's libSystem is the same on every Apple platform.

use std::ffi::{CStr, CString, OsStr};
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf};
use std::ptr::NonNull;

use desen_core::unicode::normalize::nfc;

use crate::Problem;
use crate::files::RESPONSE_SIZE;

pub struct Directory {
    root: File,
    path: PathBuf,
}

impl Directory {
    pub fn open(path: &Path) -> Result<Self, Problem> {
        let root = OpenOptions::new()
            .read(true)
            .custom_flags(ffi::O_NOFOLLOW | ffi::O_DIRECTORY | ffi::O_CLOEXEC)
            .open(path)
            .map_err(problem)?;
        Ok(Self { root, path: path.to_path_buf() })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Native relative paths retain their original bytes for openat;
    /// only the map keys are normalized for the language's text values.
    pub fn paths(&self) -> Result<Vec<(String, PathBuf)>, Problem> {
        self.collect_paths(false)
    }

    /// Source snapshots omit hidden entries before opening or walking them.
    pub fn visible_paths(&self) -> Result<Vec<(String, PathBuf)>, Problem> {
        self.collect_paths(true)
    }

    fn collect_paths(&self, visible: bool) -> Result<Vec<(String, PathBuf)>, Problem> {
        let mut pending = vec![(PathBuf::new(), self.root.try_clone().map_err(problem)?)];
        let mut paths = Vec::new();
        let mut bytes = 0u64;
        while let Some((relative, directory)) = pending.pop() {
            for name in names(&directory).map_err(problem)? {
                let name = name.map_err(problem)?;
                if visible && name.as_bytes().starts_with(b".") {
                    continue;
                }
                let file = open_at(&directory, &name, false).map_err(problem)?;
                let metadata = file.metadata().map_err(problem)?;
                let path = relative.join(&name);
                if metadata.is_dir() {
                    pending.push((path, file));
                } else if metadata.is_file() {
                    let key = nfc(path
                        .to_str()
                        .ok_or_else(|| Problem("a selected file name is not UTF-8".into()))?);
                    bytes = bytes.saturating_add(metadata.len()).saturating_add(key.len() as u64);
                    if bytes > RESPONSE_SIZE {
                        return Err(Problem(format!(
                            "the selected directory is larger than {RESPONSE_SIZE} bytes"
                        )));
                    }
                    paths.push((key, path));
                } else {
                    return Err(Problem("a selected entry is not a regular file or directory".into()));
                }
            }
        }
        paths.sort_by(|a, b| a.0.cmp(&b.0));
        if paths.windows(2).any(|pair| pair[0].0 == pair[1].0) {
            return Err(Problem("a relative file path repeats after normalization".into()));
        }
        Ok(paths)
    }

    pub fn read(&self, path: &Path, limit: u64) -> Result<Vec<u8>, Problem> {
        let parts = path
            .components()
            .map(|part| match part {
                Component::Normal(name) => Ok(name),
                _ => Err(Problem("a selected file path is not relative".into())),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let (name, parents) =
            parts.split_last().ok_or_else(|| Problem("a selected file path is empty".into()))?;
        let mut directory = self.root.try_clone().map_err(problem)?;
        for parent in parents {
            directory = open_at(&directory, parent, true).map_err(problem)?;
        }
        let file = open_at(&directory, name, false).map_err(problem)?;
        let metadata = file.metadata().map_err(problem)?;
        if !metadata.is_file() {
            return Err(Problem("a selected entry is not a regular file".into()));
        }
        if metadata.len() > limit {
            return Err(Problem(format!("the selected directory is larger than {RESPONSE_SIZE} bytes")));
        }
        let mut bytes = Vec::new();
        file.take(limit.saturating_add(1)).read_to_end(&mut bytes).map_err(problem)?;
        if bytes.len() as u64 > limit {
            return Err(Problem(format!("the selected directory is larger than {RESPONSE_SIZE} bytes")));
        }
        Ok(bytes)
    }
}

fn problem(error: io::Error) -> Problem {
    Problem(format!("cannot read the selected directory: {error}"))
}

fn open_at(directory: &File, name: &OsStr, require_directory: bool) -> io::Result<File> {
    let name =
        CString::new(name.as_bytes()).map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
    let flags = ffi::O_NOFOLLOW
        | ffi::O_CLOEXEC
        | ffi::O_NONBLOCK
        | if require_directory { ffi::O_DIRECTORY } else { 0 };
    // SAFETY: the descriptor is live and the name is NUL-terminated.
    // No O_CREAT flag is used, so openat takes no variadic mode argument.
    let fd = unsafe { ffi::openat(directory.as_raw_fd(), name.as_ptr(), flags) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: openat returned a new owned descriptor; File closes it.
    Ok(unsafe { File::from_raw_fd(fd) })
}

struct Stream(NonNull<ffi::DirectoryStream>);

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: fdopendir created the stream and it is closed once here.
        unsafe { ffi::closedir(self.0.as_ptr()) };
    }
}

struct Names {
    stream: Stream,
    done: bool,
}

fn names(directory: &File) -> io::Result<Names> {
    // A separate open description keeps readdir's cursor off the anchor.
    let fd = open_at(directory, OsStr::new("."), true)?.into_raw_fd();
    // SAFETY: fd is an owned directory descriptor; fdopendir takes its
    // ownership on success and leaves it with us on failure.
    let raw = unsafe { ffi::fdopendir(fd) };
    let Some(stream) = NonNull::new(raw).map(Stream) else {
        let error = io::Error::last_os_error();
        // SAFETY: fdopendir failed, so fd still belongs to us.
        drop(unsafe { File::from_raw_fd(fd) });
        return Err(error);
    };
    Ok(Names { stream, done: false })
}

impl Iterator for Names {
    type Item = io::Result<std::ffi::OsString>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        loop {
            // SAFETY: __error returns this thread's errno cell; the live
            // stream owns each entry until the next readdir call.
            let entry = unsafe {
                *ffi::__error() = 0;
                ffi::readdir(self.stream.0.as_ptr())
            };
            if entry.is_null() {
                let error = io::Error::last_os_error();
                self.done = true;
                if error.raw_os_error() == Some(0) {
                    return None;
                }
                return Some(Err(error));
            }
            // SAFETY: a Darwin dirent's name is NUL-terminated and remains
            // live until readdir is called again; it is copied now.
            let name = unsafe { CStr::from_ptr(std::ptr::addr_of!((*entry).name).cast()) }.to_bytes();
            if name != b"." && name != b".." {
                return Some(Ok(OsStr::from_bytes(name).to_owned()));
            }
        }
    }
}

/// libSystem's declarations for the reader above; no other file of this
/// crate declares `extern` items.
#[allow(non_camel_case_types)]
mod ffi {
    use std::ffi::{c_char, c_int};
    use std::marker::{PhantomData, PhantomPinned};

    /// `DIR`: only ever behind a pointer.
    #[repr(C)]
    pub struct DirectoryStream {
        _data: [u8; 0],
        _marker: PhantomData<(*mut u8, PhantomPinned)>,
    }

    /// Darwin's 64-bit inode `struct dirent` (SDK sys/dirent.h).
    #[repr(C)]
    pub struct DirectoryEntry {
        pub inode: u64,
        pub seek_offset: u64,
        pub record_length: u16,
        pub name_length: u16,
        pub kind: u8,
        pub name: [c_char; 1024],
    }

    // Darwin SDK sys/fcntl.h: all opens here are read-only and never create.
    pub const O_NONBLOCK: c_int = 0x00000004;
    pub const O_NOFOLLOW: c_int = 0x00000100;
    pub const O_DIRECTORY: c_int = 0x00100000;
    pub const O_CLOEXEC: c_int = 0x01000000;

    unsafe extern "C" {
        pub fn openat(directory: c_int, path: *const c_char, flags: c_int, ...) -> c_int;
        #[cfg_attr(all(target_os = "macos", target_arch = "x86_64"), link_name = "fdopendir$INODE64")]
        pub fn fdopendir(fd: c_int) -> *mut DirectoryStream;
        #[cfg_attr(all(target_os = "macos", target_arch = "x86_64"), link_name = "readdir$INODE64")]
        pub fn readdir(directory: *mut DirectoryStream) -> *mut DirectoryEntry;
        pub fn closedir(directory: *mut DirectoryStream) -> c_int;
        pub fn __error() -> *mut c_int;
    }
}
