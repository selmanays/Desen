//! User-granted file destinations. A worker writes and syncs bytes before the
//! receipt; cancellation drops queued work and leaves the destination intact.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};

use desen_frame::{DataErrorKind, DataPart, DataReply, ReplyValue};

static NEXT: AtomicU64 = AtomicU64::new(1);

pub enum Source {
    Bytes(Vec<u8>),
    Temporary(PathBuf),
}
impl Drop for Source {
    fn drop(&mut self) {
        if let Self::Temporary(path) = self {
            let _ = fs::remove_file(path);
        }
    }
}

struct Job {
    id: u64,
    path: PathBuf,
    source: Source,
    cancelled: Arc<Mutex<bool>>,
}

pub struct FileSaveWorker {
    send: Option<mpsc::Sender<Job>>,
    receive: mpsc::Receiver<DataReply>,
    thread: Option<JoinHandle<()>>,
    active: BTreeMap<u64, Arc<Mutex<bool>>>,
}
impl Default for FileSaveWorker {
    fn default() -> Self {
        let (send, jobs) = mpsc::channel::<Job>();
        let (replies, receive) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("desen-file-save".into())
            .spawn(move || {
                for job in jobs {
                    let result = write(&job.path, &job.source, &job.cancelled);
                    drop(job.source);
                    let part = match result {
                        Ok(()) => DataPart::End { value: ReplyValue::None },
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => DataPart::Cancelled,
                        Err(error) => DataPart::Error {
                            kind: if error.kind() == io::ErrorKind::PermissionDenied {
                                DataErrorKind::Denied
                            } else {
                                DataErrorKind::Network
                            },
                            message: error.to_string(),
                        },
                    };
                    if replies.send(DataReply { request: job.id, part }).is_err() {
                        break;
                    }
                }
            })
            .ok();
        Self { send: thread.as_ref().map(|_| send), receive, thread, active: BTreeMap::new() }
    }
}
impl FileSaveWorker {
    pub fn submit(&mut self, id: u64, path: PathBuf, source: Source) -> Result<(), String> {
        self.cancel(id);
        let cancelled = Arc::new(Mutex::new(false));
        self.send
            .as_ref()
            .ok_or("file save worker unavailable")?
            .send(Job { id, path, source, cancelled: cancelled.clone() })
            .map_err(|_| "file save worker stopped")?;
        self.active.insert(id, cancelled);
        Ok(())
    }
    pub fn cancel(&mut self, id: u64) {
        if let Some(cancelled) = self.active.remove(&id)
            && let Ok(mut cancelled) = cancelled.lock()
        {
            *cancelled = true;
        }
    }
    pub fn pending(&self) -> bool {
        !self.active.is_empty()
    }
    pub fn take(&mut self) -> Vec<DataReply> {
        self.receive.try_iter().filter(|reply| self.active.remove(&reply.request).is_some()).collect()
    }
}
impl Drop for FileSaveWorker {
    fn drop(&mut self) {
        for cancelled in self.active.values() {
            if let Ok(mut cancelled) = cancelled.lock() {
                *cancelled = true;
            }
        }
        self.send.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn live(cancelled: &Mutex<bool>) -> io::Result<()> {
    if cancelled.lock().is_ok_and(|value| !*value) {
        Ok(())
    } else {
        Err(io::Error::from(io::ErrorKind::Interrupted))
    }
}

fn write(path: &Path, source: &Source, cancelled: &Mutex<bool>) -> io::Result<()> {
    live(cancelled)?;
    let parent = path.parent().ok_or_else(|| io::Error::other("save destination has no parent"))?;
    let mut input: Box<dyn Read + '_> = match source {
        Source::Bytes(bytes) => Box::new(bytes.as_slice()),
        Source::Temporary(path) => Box::new(File::open(path)?),
    };
    let (temporary, mut output) = loop {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let temporary = parent.join(format!(".desen-save-{}-{id}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&temporary) {
            Ok(file) => break (temporary, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    let result = (|| {
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            live(cancelled)?;
            let count = input.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            output.write_all(&buffer[..count])?;
        }
        output.sync_all()?;
        // Only the atomic rename shares the cancellation lock. Neither copying
        // nor disk syncing holds up the main thread's cancellation request.
        {
            let cancelled = cancelled.lock().map_err(|_| io::Error::from(io::ErrorKind::Interrupted))?;
            if *cancelled {
                return Err(io::Error::from(io::ErrorKind::Interrupted));
            }
            fs::rename(&temporary, path)?;
        }
        File::open(parent)?.sync_all()
    })();
    let _ = fs::remove_file(&temporary);
    result
}

#[cfg(test)]
mod tests {
    use super::super::storage::tests::TempDir;
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn binary_and_downloaded_files_commit_before_the_none_receipt() {
        let folder = TempDir::new("file-save");
        let path = folder.0.join("archive.zip");
        let bytes = b"PK\x03\x04\0\xff\xfe";
        fs::write(&path, b"previous").unwrap();
        let mut worker = FileSaveWorker::default();
        worker.submit(1, path.clone(), Source::Bytes(bytes.to_vec())).unwrap();
        assert_eq!(wait(&mut worker)[0].part, DataPart::End { value: ReplyValue::None });
        assert_eq!(fs::read(&path).unwrap(), bytes);
        let downloaded = folder.0.join("downloaded.tmp");
        fs::write(&downloaded, b"new bytes").unwrap();
        worker.submit(2, path.clone(), Source::Temporary(downloaded.clone())).unwrap();
        assert_eq!(wait(&mut worker)[0].part, DataPart::End { value: ReplyValue::None });
        assert_eq!(fs::read(path).unwrap(), b"new bytes");
        assert!(!downloaded.exists(), "downloaded temporary bytes are released after committing");
    }

    #[test]
    fn cancellation_preserves_the_existing_destination_and_write_errors_are_terminal() {
        let folder = TempDir::new("file-save-cancel");
        let path = folder.0.join("kept.zip");
        fs::write(&path, b"kept").unwrap();
        let downloaded = folder.0.join("downloaded.tmp");
        fs::write(&downloaded, b"replacement").unwrap();
        let source = Source::Temporary(downloaded.clone());
        assert_eq!(write(&path, &source, &Mutex::new(true)).unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert_eq!(fs::read(&path).unwrap(), b"kept");
        drop(source);
        assert!(!downloaded.exists());
        let mut worker = FileSaveWorker::default();
        worker.submit(3, folder.0.join("missing").join("file"), Source::Bytes(vec![1])).unwrap();
        assert!(matches!(wait(&mut worker)[0].part, DataPart::Error { kind: DataErrorKind::Network, .. }));
        assert!(!worker.pending());
    }

    fn wait(worker: &mut FileSaveWorker) -> Vec<DataReply> {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let replies = worker.take();
            if !replies.is_empty() {
                return replies;
            }
            assert!(Instant::now() < deadline, "file save worker did not reply");
            thread::sleep(Duration::from_millis(1));
        }
    }
}
