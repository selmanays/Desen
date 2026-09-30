//! Actual file writes and cancellable download sinks (09 §5.3).
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use desen_frame::{DataErrorKind, DataPart, DataReply, ReplyValue, Response, ResponsePart};

/// The pending save chooser and, once chosen, its private partial file.
#[derive(Default)]
pub struct Saves {
    entries: BTreeMap<u64, Entry>,
}

#[derive(Default)]
struct Entry {
    file: Option<AtomicFile>,
    total: Option<u64>,
    received: u64,
    headed: bool,
}

impl Saves {
    pub fn begin(&mut self, id: u64) {
        self.entries.insert(id, Entry::default());
    }

    pub fn contains(&self, id: u64) -> bool {
        self.entries.contains_key(&id)
    }

    /// A cancelled chooser does not create or replace a file afterward.
    pub fn prepare(&mut self, id: u64, path: &Path) -> io::Result<bool> {
        let Some(entry) = self.entries.get_mut(&id) else { return Ok(false) };
        entry.file = Some(AtomicFile::new(path, id)?);
        Ok(true)
    }

    pub fn content(&mut self, id: u64, bytes: &[u8]) -> Option<DataReply> {
        let mut entry = self.entries.remove(&id)?;
        let result =
            entry.file.take().ok_or_else(|| io::Error::other("no selected file")).and_then(|mut f| {
                f.file.write_all(bytes)?;
                f.commit()
            });
        Some(reply(id, result))
    }

    pub fn cancel(&mut self, id: u64) {
        self.entries.remove(&id);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Returns no value for a late response or an unmeasurable progress update.
    pub fn response(&mut self, response: &Response) -> Option<DataReply> {
        let id = response.request;
        let entry = self.entries.get_mut(&id)?;
        let part = match &response.part {
            ResponsePart::Head { status, headers } => {
                if entry.headed || !(200..300).contains(status) {
                    Some(error(format!("file download HTTP {status}")))
                } else {
                    entry.headed = true;
                    // NSURLSession may deliver decoded bytes. Its complete
                    // response headers can establish identity, but an encoded
                    // Content-Length cannot measure those delivered bytes.
                    let same_bytes = headers.iter().all(|header| {
                        !header.name.eq_ignore_ascii_case("content-encoding")
                            || header.value.trim().eq_ignore_ascii_case("identity")
                    });
                    entry.total = same_bytes
                        .then(|| {
                            headers
                                .iter()
                                .find(|h| h.name.eq_ignore_ascii_case("content-length"))
                                .and_then(|h| h.value.parse::<u64>().ok())
                                .filter(|n| *n > 0)
                        })
                        .flatten();
                    None
                }
            }
            ResponsePart::Chunk { bytes } => {
                let write = entry
                    .file
                    .as_mut()
                    .filter(|_| entry.headed)
                    .ok_or_else(|| io::Error::other("file download has no response head"))
                    .and_then(|f| f.file.write_all(bytes));
                match write {
                    Err(e) => Some(error(e.to_string())),
                    Ok(()) => {
                        entry.received = entry.received.saturating_add(bytes.len() as u64);
                        return entry.total.map(|total| DataReply {
                            request: id,
                            part: DataPart::Update {
                                value: ReplyValue::Record(vec![(
                                    "progress".into(),
                                    ReplyValue::Number((entry.received as f64 / total as f64).min(1.0)),
                                )]),
                            },
                        });
                    }
                }
            }
            ResponsePart::Progress { .. } => None,
            ResponsePart::End => {
                let entry = self.entries.remove(&id)?;
                let result = entry
                    .file
                    .filter(|_| entry.headed)
                    .ok_or_else(|| io::Error::other("file download has no response head"))
                    .and_then(AtomicFile::commit);
                return Some(reply(id, result));
            }
            ResponsePart::Error { reason } => Some(error(format!("file download failed: {reason:?}"))),
        };
        if part.is_some() {
            self.entries.remove(&id);
        }
        part.map(|part| DataReply { request: id, part })
    }
}

fn error(message: String) -> DataPart {
    DataPart::Error { kind: DataErrorKind::Network, message }
}

fn reply(id: u64, result: io::Result<()>) -> DataReply {
    DataReply {
        request: id,
        part: result.map_or_else(|e| error(e.to_string()), |()| DataPart::End { value: ReplyValue::None }),
    }
}

/// A failed or cancelled write keeps the user's previous file untouched.
struct AtomicFile {
    file: File,
    temporary: PathBuf,
    target: PathBuf,
}

impl AtomicFile {
    fn new(target: &Path, id: u64) -> io::Result<Self> {
        let parent = target.parent().ok_or_else(|| io::Error::other("file has no parent"))?;
        for serial in 0..u64::MAX {
            let temporary = parent.join(format!(".desen-save-{}-{id}-{serial}", std::process::id()));
            match OpenOptions::new().write(true).create_new(true).open(&temporary) {
                Ok(file) => return Ok(Self { file, temporary, target: target.to_path_buf() }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::other("no temporary filename available"))
    }

    fn commit(self) -> io::Result<()> {
        self.file.sync_all()?;
        fs::rename(&self.temporary, &self.target)
    }
}

impl Drop for AtomicFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.temporary);
    }
}
