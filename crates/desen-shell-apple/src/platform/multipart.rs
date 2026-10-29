//! Native multipart uploads through a bounded CFStream pair. The writer
//! owns real host grants; Foundation reads the other endpoint off-thread.
//! No complete-body RAM buffer or temporary disk copy is made.

use std::ffi::c_void;
use std::io::{self, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use desen_frame::{BodyPart, PartContent};
use desen_shell_native::files::{Files, GrantReader};

use super::ffi::{
    CFReadStreamClose, CFRelease, CFStreamCreateBoundPair, CFWriteStreamClose, CFWriteStreamOpen,
    CFWriteStreamWrite, Object,
};
use super::objc::{Error, Id};

const TRANSFER: usize = 64 * 1024;
const METADATA_LIMIT: usize = 16 * 1024 * 1024;

#[derive(Clone)]
enum Segment {
    Bytes(Arc<Vec<u8>>),
    File(GrantReader),
}

/// Replayable body with actual byte length and fresh OS-random boundary.
#[derive(Clone)]
pub struct Plan {
    segments: Vec<Segment>,
    length: u64,
    content_type: String,
}
impl Plan {
    pub fn new(parts: Vec<BodyPart>, files: &Files) -> Result<Self, Error> {
        let boundary =
            format!("desen-{:016x}{:016x}", super::system::fresh_seed()?, super::system::fresh_seed()?);
        let mut plan = Self {
            segments: Vec::new(),
            length: 0,
            content_type: format!("multipart/form-data; boundary={boundary}"),
        };
        let mut metadata = 0usize;
        for part in parts {
            if part.name.contains('\0')
                || part.filename.as_ref().is_some_and(|name| name.contains('\0'))
                || part.mime_type.contains(['\r', '\n', '\0'])
            {
                return Err(Error::Nil("multipart metadata is not a valid header"));
            }
            let mut header =
                format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"", escape(&part.name));
            if let Some(filename) = &part.filename {
                header.push_str(&format!("; filename=\"{}\"", escape(filename)));
            }
            header.push_str("\r\n");
            if !part.mime_type.is_empty() {
                header.push_str(&format!("Content-Type: {}\r\n", part.mime_type));
            }
            header.push_str("\r\n");
            metadata = metadata.checked_add(header.len()).ok_or(Error::Nil("multipart metadata overflow"))?;
            if metadata > METADATA_LIMIT {
                return Err(Error::Nil("multipart metadata exceeds RESPONSE_SIZE"));
            }
            plan.bytes(header.into_bytes())?;
            match part.content {
                PartContent::Bytes(bytes) => plan.bytes(bytes)?,
                PartContent::File(file) => {
                    if part.filename.as_deref() != Some(file.name.as_str())
                        || part.mime_type != file.mime_type
                    {
                        return Err(Error::Nil("multipart file metadata does not match its grant"));
                    }
                    let reader = files
                        .reader(&file)
                        .map_err(|_| Error::Nil("multipart file reference is unavailable or changed"))?;
                    plan.length = plan
                        .length
                        .checked_add(file.size)
                        .ok_or(Error::Nil("multipart body length overflow"))?;
                    plan.segments.push(Segment::File(reader));
                }
            }
            plan.bytes(b"\r\n".to_vec())?;
        }
        plan.bytes(format!("--{boundary}--\r\n").into_bytes())?;
        Ok(plan)
    }
    fn bytes(&mut self, bytes: Vec<u8>) -> Result<(), Error> {
        self.length = self
            .length
            .checked_add(bytes.len() as u64)
            .ok_or(Error::Nil("multipart body length overflow"))?;
        self.segments.push(Segment::Bytes(Arc::new(bytes)));
        Ok(())
    }
    pub fn content_type(&self) -> &str {
        &self.content_type
    }
    pub fn length(&self) -> u64 {
        self.length
    }

    /// Starts only the bounded writer; the caller gives input() to
    /// NSURLRequest. The callback reports an I/O failure without paths,
    /// body bytes or credentials. It never borrows an app view.
    pub fn start(&self, failed: Arc<dyn Fn() + Send + Sync>) -> Result<Upload, Error> {
        let mut input = std::ptr::null_mut();
        let mut output = std::ptr::null_mut();
        // SAFETY: valid out-pointers; both resulting endpoints follow the
        // Create Rule. Each endpoint is used by one owning side only.
        unsafe {
            CFStreamCreateBoundPair(std::ptr::null(), &mut input, &mut output, TRANSFER as isize);
        }
        // SAFETY: the Create Rule gives one owned read endpoint, toll-free
        // bridged to NSInputStream; Id takes that owner or rejects nil.
        let Some(input) = (unsafe { Id::<Object>::from_owned(input.cast()) }) else {
            if !output.is_null() {
                // SAFETY: no writer started; release the remaining +1
                // endpoint returned by CFStreamCreateBoundPair exactly once.
                unsafe {
                    CFRelease(output);
                }
            }
            return Err(Error::Nil("multipart read stream"));
        };
        if output.is_null() {
            // SAFETY: this retained read endpoint has not been handed to
            // Foundation; closing it precedes its normal Id release.
            unsafe {
                CFReadStreamClose(input.as_ptr().cast());
            }
            return Err(Error::Nil("multipart write stream"));
        }
        let writer = Output(output);
        let cancelled = Arc::new(AtomicBool::new(false));
        let stopped = cancelled.clone();
        let plan = self.clone();
        let spawned = std::thread::Builder::new().name("desen-multipart".into()).spawn(move || {
            let mut reader = Reader { plan, segment: 0, offset: 0 };
            let mut bytes = [0u8; TRANSFER];
            // SAFETY: the write endpoint is now exclusively owned here.
            let opened = unsafe { CFWriteStreamOpen(writer.0) != 0 };
            let result = if opened {
                (|| -> io::Result<()> {
                    while !stopped.load(Ordering::Acquire) {
                        let count = reader.read(&mut bytes)?;
                        if count == 0 {
                            return Ok(());
                        }
                        let mut sent = 0;
                        while sent < count {
                            if stopped.load(Ordering::Acquire) {
                                return Ok(());
                            }
                            // SAFETY: bytes[sent..count] is initialized;
                            // CFWriteStream may block at its bounded pipe.
                            let written = unsafe {
                                CFWriteStreamWrite(
                                    writer.0,
                                    bytes[sent..count].as_ptr(),
                                    (count - sent) as isize,
                                )
                            };
                            if written <= 0 {
                                return Err(io::Error::other("multipart pipe closed"));
                            }
                            sent += written as usize;
                        }
                    }
                    Ok(())
                })()
            } else {
                Err(io::Error::other("multipart pipe did not open"))
            };
            if result.is_err() && !stopped.load(Ordering::Acquire) {
                failed();
            }
            drop(writer);
        });
        if spawned.is_err() {
            cancelled.store(true, Ordering::Release);
            // SAFETY: input remains locally retained and no request owns
            // it. The failed spawn drops its writer closure separately.
            unsafe {
                CFReadStreamClose(input.as_ptr().cast());
            }
            return Err(Error::Unavailable("multipart writer thread"));
        }
        Ok(Upload { input, cancelled })
    }
}
impl std::fmt::Debug for Plan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MultipartPlan")
            .field("length", &self.length)
            .field("segments", &self.segments.len())
            .finish()
    }
}
fn escape(text: &str) -> String {
    text.replace('\r', "%0D").replace('\n', "%0A").replace('"', "%22")
}

struct Reader {
    plan: Plan,
    segment: usize,
    offset: usize,
}
impl Read for Reader {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        if bytes.is_empty() {
            return Ok(0);
        }
        while let Some(segment) = self.plan.segments.get_mut(self.segment) {
            let count = match segment {
                Segment::Bytes(content) => {
                    let available = &content[self.offset..];
                    let count = bytes.len().min(available.len());
                    bytes[..count].copy_from_slice(&available[..count]);
                    self.offset += count;
                    count
                }
                Segment::File(reader) => reader.read(bytes)?,
            };
            if count > 0 {
                return Ok(count);
            }
            self.segment += 1;
            self.offset = 0;
        }
        Ok(0)
    }
}

/// The read endpoint stays in the client until end/cancel/close. Closing
/// it unblocks the writer; Drop never joins a worker on the UI thread.
pub struct Upload {
    input: Id<Object>,
    cancelled: Arc<AtomicBool>,
}
impl Upload {
    pub fn input(&self) -> *mut Object {
        self.input.as_ptr()
    }
}
impl Drop for Upload {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        // SAFETY: owns the read endpoint; its writer owns the other one.
        unsafe {
            CFReadStreamClose(self.input.as_ptr().cast());
        }
    }
}
// SAFETY: the CF read endpoint is a Foundation body stream, not UI state.
// Rust transfers its retained owner between delegate and client queues;
// Foundation owns reads, and cancellation closes it before releasing it.
unsafe impl Send for Upload {}

struct Output(*mut c_void);
// SAFETY: the +1 write endpoint moves exclusively into its writer closure.
// Failed spawn drops it on the caller; a running writer uses it alone.
unsafe impl Send for Output {}
impl Drop for Output {
    fn drop(&mut self) {
        // SAFETY: Output owns one non-null Create Rule endpoint and is
        // never cloned; close is valid in its current stream state and
        // release consumes the sole owner after the writer stops using it.
        unsafe {
            CFWriteStreamClose(self.0);
            CFRelease(self.0);
        }
    }
}
