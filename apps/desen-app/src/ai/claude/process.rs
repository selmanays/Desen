//! Bounded, private subprocesses. No provider credentials are inspected here.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicBool, AtomicUsize, Ordering},
    mpsc,
};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use super::{Failure, FailureKind, Inner, ProcessLimits};
use crate::ai::{EditorLease, Generation};

#[derive(Clone)]
pub(super) struct Stop {
    pub flags: Vec<Arc<AtomicBool>>,
    pub deadline: Instant,
    pub auth_deadline: Option<Instant>,
    pub cancelled: Option<Arc<AtomicBool>>,
    pub lease: Option<EditorLease>,
}

impl Stop {
    pub fn generation(&mut self, generation: &Generation<'_>, timeout: std::time::Duration) {
        self.flags.push(generation.auth_cancelled.clone());
        self.deadline = Instant::now() + timeout;
        self.auth_deadline = Some(generation.auth_deadline);
        self.cancelled = Some(generation.cancelled.clone());
        self.lease = Some(generation.editor_lease.clone());
    }

    pub fn check(&self) -> Result<(), Failure> {
        let now = Instant::now();
        let kind = if self.flags.iter().any(|flag| flag.load(Ordering::Acquire))
            || self.auth_deadline.is_some_and(|deadline| now >= deadline)
        {
            Some(FailureKind::Reauthentication)
        } else if self.cancelled.as_ref().is_some_and(|flag| flag.load(Ordering::Acquire)) {
            Some(FailureKind::InvalidState)
        } else if self.lease.as_ref().is_some_and(EditorLease::is_cancelled) {
            Some(FailureKind::Missing)
        } else if now >= self.deadline {
            Some(FailureKind::Timeout)
        } else {
            None
        };
        kind.map_or(Ok(()), |kind| Err(Failure::new(kind)))
    }

    pub fn cancelled(&self) -> bool {
        self.check().is_err()
    }
}

pub(super) struct Permit(Arc<AtomicUsize>);

impl Permit {
    pub fn acquire(counter: &Arc<AtomicUsize>, maximum: usize) -> Result<Self, Failure> {
        counter
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| (n < maximum).then(|| n + 1))
            .map_err(|_| Failure::new(FailureKind::ResourceLimit))?;
        Ok(Self(counter.clone()))
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

#[derive(Default)]
pub(super) struct Registry(Mutex<Vec<Weak<Mutex<Child>>>>);

impl Registry {
    fn register(&self, child: &Arc<Mutex<Child>>) -> Result<(), Failure> {
        let mut children = self.0.lock().map_err(|_| super::unavailable())?;
        children.retain(|child| child.strong_count() != 0);
        children.push(Arc::downgrade(child));
        Ok(())
    }
    pub fn shutdown(&self) {
        let children = self
            .0
            .lock()
            .map(|children| children.iter().filter_map(Weak::upgrade).collect::<Vec<_>>())
            .unwrap_or_default();
        for child in children {
            terminate(&child);
        }
    }
}

enum Chunk {
    Bytes(Vec<u8>),
    Failed,
}

struct WriteRequest {
    text: String,
    done: mpsc::SyncSender<Result<(), ()>>,
}

pub(super) struct Process {
    child: Arc<Mutex<Child>>,
    input: Option<mpsc::SyncSender<WriteRequest>>,
    output: Option<mpsc::Receiver<Chunk>>,
    writer: Option<JoinHandle<()>>,
    reader: Option<JoinHandle<()>>,
    watcher: Option<JoinHandle<()>>,
    finished: Arc<AtomicBool>,
    pub stop: Arc<Mutex<Stop>>,
    limits: ProcessLimits,
    buffer: Vec<u8>,
    bytes: usize,
    frames: usize,
    _permit: Permit,
    _profile_permit: Permit,
}

impl Process {
    pub fn spawn(
        inner: &Inner,
        profile: &Path,
        args: &[String],
        stop: Stop,
        output: bool,
    ) -> Result<Self, Failure> {
        let permit = Permit::acquire(&inner.processes, inner.config.limits.processes)?;
        Self::spawn_reserved(inner, profile, args, stop, output, permit)
    }

    pub fn spawn_reserved(
        inner: &Inner,
        profile: &Path,
        args: &[String],
        stop: Stop,
        output: bool,
        permit: Permit,
    ) -> Result<Self, Failure> {
        if inner.closed.load(Ordering::Acquire) {
            return Err(Failure::new(FailureKind::Reauthentication));
        }
        stop.check()?;
        let profile_permit = {
            let mut profiles = inner.profile_processes.lock().map_err(|_| super::unavailable())?;
            if inner.closed.load(Ordering::Acquire) {
                return Err(Failure::new(FailureKind::Reauthentication));
            }
            stop.check()?;
            let counter =
                profiles.entry(profile.to_path_buf()).or_insert_with(|| Arc::new(AtomicUsize::new(0)));
            Permit::acquire(counter, inner.config.limits.processes)?
        };
        let mut command = Command::new(&inner.config.executable);
        command
            .args(args)
            .env_clear()
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin")
            .env("HOME", profile.join("home"))
            .env("CLAUDE_CONFIG_DIR", profile.join("config"))
            .env("XDG_CONFIG_HOME", profile.join("home/.config"))
            .env("TMPDIR", profile.join("tmp"))
            .current_dir(profile.join("work"))
            .stdin(if output { Stdio::piped() } else { Stdio::null() })
            .stdout(if output { Stdio::piped() } else { Stdio::null() })
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command.spawn().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        let input = child.stdin.take();
        let (sender, receiver) = mpsc::sync_channel(1);
        let stdout = child.stdout.take();
        let child = Arc::new(Mutex::new(child));
        if inner.children.register(&child).is_err() || inner.closed.load(Ordering::Acquire) {
            terminate(&child);
            if let Ok(mut child) = child.lock() {
                let _ = child.wait();
            }
            return Err(super::unavailable());
        }
        let reader = if let Some(mut output) = stdout {
            let spawned = thread::Builder::new().name("claude-output".into()).spawn(move || {
                let mut buffer = [0; 8192];
                loop {
                    match output.read(&mut buffer) {
                        Ok(0) => break,
                        Ok(n) => {
                            if sender.send(Chunk::Bytes(buffer[..n].to_vec())).is_err() {
                                break;
                            }
                        }
                        Err(_) => {
                            let _ = sender.send(Chunk::Failed);
                            break;
                        }
                    }
                }
            });
            match spawned {
                Ok(reader) => Some(reader),
                Err(_) => {
                    terminate(&child);
                    if let Ok(mut child) = child.lock() {
                        let _ = child.wait();
                    }
                    return Err(super::unavailable());
                }
            }
        } else {
            None
        };
        let (input, writer) = if let Some(mut input) = input {
            let (sender, writes) = mpsc::sync_channel::<WriteRequest>(1);
            let spawned = thread::Builder::new().name("claude-input".into()).spawn(move || {
                while let Ok(request) = writes.recv() {
                    let result = input
                        .write_all(request.text.as_bytes())
                        .and_then(|()| input.write_all(b"\n"))
                        .and_then(|()| input.flush());
                    let failed = result.is_err();
                    let _ = request.done.send(result.map_err(|_| ()));
                    if failed {
                        break;
                    }
                }
            });
            match spawned {
                Ok(writer) => (Some(sender), Some(writer)),
                Err(_) => {
                    terminate(&child);
                    drop(receiver);
                    if let Ok(mut child) = child.lock() {
                        let _ = child.wait();
                    }
                    if let Some(reader) = reader {
                        let _ = reader.join();
                    }
                    return Err(super::unavailable());
                }
            }
        } else {
            (None, None)
        };
        let stop = Arc::new(Mutex::new(stop));
        let finished = Arc::new(AtomicBool::new(false));
        let watching_child = child.clone();
        let watching_stop = stop.clone();
        let watching_finished = finished.clone();
        let interval = inner.config.limits.poll_interval;
        let watcher = thread::Builder::new().name("claude-cancellation".into()).spawn(move || {
            while !watching_finished.load(Ordering::Acquire) {
                if watching_stop.lock().map_or(true, |stop| stop.cancelled()) {
                    terminate(&watching_child);
                    break;
                }
                thread::sleep(interval);
            }
        });
        let watcher = match watcher {
            Ok(watcher) => watcher,
            Err(_) => {
                terminate(&child);
                drop(receiver);
                drop(input);
                if let Ok(mut child) = child.lock() {
                    let _ = child.wait();
                }
                if let Some(reader) = reader {
                    let _ = reader.join();
                }
                if let Some(writer) = writer {
                    let _ = writer.join();
                }
                return Err(super::unavailable());
            }
        };
        Ok(Self {
            child,
            input,
            output: Some(receiver),
            writer,
            reader,
            watcher: Some(watcher),
            finished,
            stop,
            limits: inner.config.limits,
            buffer: Vec::new(),
            bytes: 0,
            frames: 0,
            _permit: permit,
            _profile_permit: profile_permit,
        })
    }

    fn active(&self) -> Result<(), Failure> {
        self.stop.lock().map_err(|_| super::unavailable())?.check()
    }

    pub fn send(&mut self, value: &desen_core::base::json::Json) -> Result<(), Failure> {
        self.active()?;
        let text = value.to_text();
        if text.len() > self.limits.frame_bytes {
            return Err(Failure::new(FailureKind::ResourceLimit));
        }
        let (done, completed) = mpsc::sync_channel(1);
        let input = self.input.as_ref().ok_or_else(|| Failure::new(FailureKind::InvalidState))?;
        input.try_send(WriteRequest { text, done }).map_err(|error| {
            Failure::new(match error {
                mpsc::TrySendError::Full(_) => FailureKind::InvalidState,
                mpsc::TrySendError::Disconnected(_) => FailureKind::InterruptedStream,
            })
        })?;
        // A child may write before reading this input. Keep both pipes moving
        // within the existing byte bound while the sole writer owns stdin.
        loop {
            self.active()?;
            match completed.try_recv() {
                Ok(result) => {
                    self.active()?;
                    return result.map_err(|()| Failure::new(FailureKind::InterruptedStream));
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Err(Failure::new(FailureKind::InterruptedStream));
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
            let output = self.output.as_ref().ok_or_else(|| Failure::new(FailureKind::InterruptedStream))?;
            if let Ok(chunk) = output.try_recv() {
                self.active()?;
                self.accept_chunk(chunk)?;
                continue;
            }
            match completed.recv_timeout(self.limits.poll_interval) {
                Ok(result) => {
                    self.active()?;
                    return result.map_err(|()| Failure::new(FailureKind::InterruptedStream));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(Failure::new(FailureKind::InterruptedStream));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }

    fn accept_chunk(&mut self, chunk: Chunk) -> Result<(), Failure> {
        let Chunk::Bytes(bytes) = chunk else {
            return Err(Failure::new(FailureKind::InterruptedStream));
        };
        self.bytes =
            self.bytes.checked_add(bytes.len()).ok_or_else(|| Failure::new(FailureKind::ResourceLimit))?;
        if self.bytes > self.limits.output_bytes {
            return Err(Failure::new(FailureKind::ResourceLimit));
        }
        self.buffer.extend(bytes);
        Ok(())
    }

    fn receive(&mut self) -> Result<bool, Failure> {
        loop {
            self.active()?;
            let output = self.output.as_ref().ok_or_else(|| Failure::new(FailureKind::InterruptedStream))?;
            let chunk = output.recv_timeout(self.limits.poll_interval);
            self.active()?;
            match chunk {
                Ok(chunk) => {
                    self.accept_chunk(chunk)?;
                    return Ok(true);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(false),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }

    pub fn frame(&mut self) -> Result<Option<String>, Failure> {
        loop {
            self.active()?;
            if let Some(end) = self.buffer.iter().position(|byte| *byte == b'\n') {
                if end > self.limits.frame_bytes {
                    return Err(Failure::new(FailureKind::ResourceLimit));
                }
                let mut line = self.buffer.drain(..=end).collect::<Vec<_>>();
                line.pop();
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                self.frames += 1;
                if self.frames > self.limits.frames {
                    return Err(Failure::new(FailureKind::ResourceLimit));
                }
                let line =
                    String::from_utf8(line).map_err(|_| Failure::new(FailureKind::InterruptedStream))?;
                if !line.trim().is_empty() {
                    return Ok(Some(line));
                }
                continue;
            }
            if self.buffer.len() > self.limits.frame_bytes {
                return Err(Failure::new(FailureKind::ResourceLimit));
            }
            if !self.receive()? {
                if self.buffer.is_empty() {
                    return Ok(None);
                }
                return Err(Failure::new(FailureKind::InterruptedStream));
            }
        }
    }

    pub fn collect(&mut self) -> Result<Vec<u8>, Failure> {
        while self.receive()? {}
        Ok(std::mem::take(&mut self.buffer))
    }

    pub fn wait(&mut self) -> Result<ExitStatus, Failure> {
        loop {
            self.active()?;
            let status = self
                .child
                .lock()
                .map_err(|_| Failure::new(FailureKind::Unavailable))?
                .try_wait()
                .map_err(|_| Failure::new(FailureKind::Unavailable))?;
            self.active()?;
            if let Some(status) = status {
                return Ok(status);
            }
            thread::sleep(self.limits.poll_interval);
        }
    }
}

fn terminate(child: &Mutex<Child>) {
    if let Ok(mut child) = child.lock() {
        // A process group also owns the CLI's local MCP/helper children. Use
        // the platform utility because this crate forbids unsafe libc calls.
        #[cfg(unix)]
        {
            let _ = Command::new("/bin/kill")
                .args(["-KILL", &format!("-{}", child.id())])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        let _ = child.kill();
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.finished.store(true, Ordering::Release);
        terminate(&self.child);
        self.input.take();
        self.output.take();
        if let Ok(mut child) = self.child.lock() {
            let _ = child.wait();
        }
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
        if let Some(watcher) = self.watcher.take() {
            let _ = watcher.join();
        }
    }
}

pub(super) fn prepare_profile(root: &Path, id: &str) -> Result<PathBuf, Failure> {
    let profile = root.join("profiles").join(id);
    for path in [
        &profile,
        &profile.join("home"),
        &profile.join("home/.config"),
        &profile.join("config"),
        &profile.join("tmp"),
        &profile.join("work"),
    ] {
        crate::storage::directory(path).map_err(|_| Failure::new(FailureKind::Unavailable))?;
    }
    Ok(profile)
}
