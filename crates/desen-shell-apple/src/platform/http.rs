//! NSURLSession transport for unary binding requests and file downloads.
//! Foundation does network I/O; delegates never borrow the view/session.
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::ffi::{CStr, c_void};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use desen_frame::{Header, HttpBody, HttpMethod, HttpRequest, NetworkFailure, Response, ResponsePart};

use super::ffi::{BOOL, Object};
use super::foundation::NSString;
use super::objc::{
    ClassBuilder, ClassRef, Encode, Error, Id, Message, Method, Sel, bool_of, ivar_offset, method, nil,
    object_type, protocol_method_types, sel, send, send_super, strip_offsets, to_bool,
};

object_type!(NSURLSession, NSURLSessionTask, DesenHttpDelegate);
const RESPONSE_LIMIT: usize = 16 * 1024 * 1024;
const STATE_IVAR: &CStr = c"desenHttpState";
static DELEGATE: OnceLock<Result<(ClassRef, isize), Error>> = OnceLock::new();
type Obj = *mut Object;

#[derive(Debug)]
struct InFlight {
    request: u64,
    deadline: Instant,
    headed: bool,
    bytes: usize,
    download: bool,
}
impl InFlight {
    fn accept_chunk(&mut self, length: usize) -> bool {
        self.bytes = self.bytes.saturating_add(length);
        self.headed && self.bytes <= RESPONSE_LIMIT
    }
}
#[derive(Debug)]
pub enum DownloadPart {
    Progress(f64),
    File(PathBuf),
    Error(NetworkFailure),
}
#[derive(Debug)]
pub struct DownloadReply {
    pub request: u64,
    pub part: DownloadPart,
}
#[derive(Default)]
struct Replies {
    active: BTreeMap<usize, InFlight>,
    messages: VecDeque<Response>,
    downloads: VecDeque<DownloadReply>,
    closed: bool,
}
impl Replies {
    fn terminal(&mut self, task: usize, part: ResponsePart) {
        if let Some(active) = self.active.remove(&task) {
            if active.download {
                let reason = match part {
                    ResponsePart::Error { reason } => reason,
                    _ => NetworkFailure::Network,
                };
                self.downloads
                    .push_back(DownloadReply { request: active.request, part: DownloadPart::Error(reason) });
            } else {
                self.messages.push_back(Response { request: active.request, part });
            }
        }
    }
    fn cancel(&mut self, request: u64) {
        self.active.retain(|_, active| active.request != request);
        self.messages.retain(|message| message.request != request);
        self.downloads.retain(|reply| {
            if reply.request != request {
                return true;
            }
            if let DownloadPart::File(path) = &reply.part {
                let _ = std::fs::remove_file(path);
            }
            false
        });
    }
    fn expire(&mut self, now: Instant) -> Vec<u64> {
        let expired: Vec<_> = self
            .active
            .iter()
            .filter(|(_, active)| !active.download && !active.headed && now >= active.deadline)
            .map(|(task, active)| (*task, active.request))
            .collect();
        for (task, _) in &expired {
            self.terminal(*task, ResponsePart::Error { reason: NetworkFailure::Timeout });
        }
        expired.into_iter().map(|(_, request)| request).collect()
    }
}

/// One package's in-flight tasks and private cookie/session state.
#[derive(Default)]
pub struct HttpClient {
    session: Option<Id<NSURLSession>>,
    delegate: Option<Id<DesenHttpDelegate>>,
    shared: Arc<Mutex<Replies>>,
    tasks: BTreeMap<u64, Id<NSURLSessionTask>>,
}
/// Closes the client in `cell` for good, calling Foundation once the
/// borrow has ended. False while the cell is borrowed: then nothing is
/// closed, and the caller reports that as a failure.
pub fn close_cell(cell: &RefCell<HttpClient>) -> bool {
    let Ok(mut client) = cell.try_borrow_mut() else { return false };
    let closing = client.close();
    drop(client);
    drop(closing);
    true
}

/// What a closed client still holds in Foundation: its session, delegate
/// and tasks. Dropped with no borrow of the client and no lock held, it
/// invalidates the session, which cancels the tasks, and releases them all.
#[must_use = "drop it once no borrow of the client is held"]
pub struct Closing {
    session: Option<Id<NSURLSession>>,
    _delegate: Option<Id<DesenHttpDelegate>>,
    _tasks: BTreeMap<u64, Id<NSURLSessionTask>>,
}

impl Drop for Closing {
    fn drop(&mut self) {
        if let Some(session) = &self.session {
            // SAFETY: invalidates this session and cancels its tasks. Delegate
            // owns its Arc until Foundation releases it; it never calls the view.
            unsafe {
                send::<_, ()>(session.as_object(), sel!(c"invalidateAndCancel"), ());
            }
        }
    }
}

impl HttpClient {
    /// Ends the client for good, once: no reply is kept or delivered, a
    /// queued downloaded file is removed, a late Foundation callback finds
    /// it closed, and nothing starts again. What Foundation still holds is
    /// returned, to be dropped once no borrow of the client is held.
    #[must_use = "drop it once no borrow of the client is held"]
    pub fn close(&mut self) -> Closing {
        if let Ok(mut shared) = self.shared.lock() {
            shared.closed = true;
            shared.active.clear();
            shared.messages.clear();
            for reply in shared.downloads.drain(..) {
                if let DownloadPart::File(path) = reply.part {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
        Closing {
            session: self.session.take(),
            _delegate: self.delegate.take(),
            _tasks: std::mem::take(&mut self.tasks),
        }
    }
    /// Whether the client was closed (or its replies can no longer be read).
    fn closed(&self) -> bool {
        self.shared.lock().map_or(true, |shared| shared.closed)
    }
    /// Starts `request`. A request that cannot start is answered with a
    /// network error, and the error is returned for the shell to report; a
    /// closed client answers nothing and starts nothing.
    pub fn send(&mut self, request: HttpRequest) -> Result<(), Error> {
        if self.closed() {
            return Err(Error::Closed("the HTTP client"));
        }
        let id = request.id;
        self.cancel(id);
        let result = self.start(&request, false);
        if result.is_err()
            && let Ok(mut shared) = self.shared.lock()
        {
            shared.messages.push_back(Response {
                request: id,
                part: ResponsePart::Error { reason: NetworkFailure::Network },
            });
        }
        result
    }
    /// A credential-free download. Foundation streams to disk; its file
    /// bypasses the core's bounded unary-response buffers. A download that
    /// cannot start is answered with a network error; a closed client
    /// answers nothing, starts nothing and says so.
    pub fn download(&mut self, id: u64, url: String) -> Result<(), Error> {
        if self.closed() {
            return Err(Error::Closed("the HTTP client"));
        }
        self.cancel(id);
        let request = HttpRequest {
            id,
            method: HttpMethod::Get,
            url,
            headers: Vec::new(),
            body: None,
            credentials: Vec::new(),
            cookies: false,
            timeout: 0,
            stream: None,
        };
        if self.start(&request, true).is_err()
            && let Ok(mut shared) = self.shared.lock()
        {
            shared
                .downloads
                .push_back(DownloadReply { request: id, part: DownloadPart::Error(NetworkFailure::Network) });
        }
        Ok(())
    }
    fn start(&mut self, request: &HttpRequest, download: bool) -> Result<(), Error> {
        if request.stream.is_some() || matches!(request.body, Some(HttpBody::Multipart(_))) {
            return Err(Error::Nil("native HTTP stream/multipart transport is unavailable"));
        }
        if !request.credentials.is_empty() {
            return Err(Error::Nil("native HTTP credential slots are unavailable; no secret was sent"));
        }
        if matches!(&request.body, Some(HttpBody::Bytes(bytes)) if bytes.len() > RESPONSE_LIMIT) {
            return Err(Error::Nil("HTTP body exceeds the response limit"));
        }
        self.ensure_session()?;
        let url = checked_url(&request.url)?;
        let request_cls = ClassRef::get(c"NSMutableURLRequest")?;
        // SAFETY: requestWithURL returns a live autoreleased NSMutableURLRequest.
        let raw: Obj = unsafe { send(request_cls.as_object(), sel!(c"requestWithURL:"), (url.as_object(),)) };
        // SAFETY: raw is nil or a live +0 request.
        let configured = unsafe { Id::<Object>::retain(raw) }.ok_or(Error::Nil("NSMutableURLRequest"))?;
        let method = NSString::new(match request.method {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
            HttpMethod::Put => "PUT",
            HttpMethod::Patch => "PATCH",
            HttpMethod::Delete => "DELETE",
        })?;
        // SAFETY: these Foundation setters have respectively NSString, double,
        // BOOL and NSUInteger arguments. Our own deadline applies until Head.
        unsafe {
            send::<_, ()>(configured.as_object(), sel!(c"setHTTPMethod:"), (method.as_object(),));
            send::<_, ()>(configured.as_object(), sel!(c"setTimeoutInterval:"), (f64::INFINITY,));
            send::<_, ()>(
                configured.as_object(),
                sel!(c"setHTTPShouldHandleCookies:"),
                (to_bool(request.cookies),),
            );
            send::<_, ()>(configured.as_object(), sel!(c"setCachePolicy:"), (1usize,));
        }
        for header in &request.headers {
            let name = NSString::new(&header.name)?;
            let value = NSString::new(&header.value)?;
            // SAFETY: addValue:forHTTPHeaderField: copies two NSStrings.
            unsafe {
                send::<_, ()>(
                    configured.as_object(),
                    sel!(c"addValue:forHTTPHeaderField:"),
                    (value.as_object(), name.as_object()),
                );
            }
        }
        if let Some(HttpBody::Bytes(bytes)) = &request.body {
            let data_cls = ClassRef::get(c"NSData")?;
            // SAFETY: NSData copies bytes.len() bytes before returning +0.
            let data: Obj = unsafe {
                send(
                    data_cls.as_object(),
                    sel!(c"dataWithBytes:length:"),
                    (bytes.as_ptr().cast::<c_void>(), bytes.len()),
                )
            };
            // SAFETY: setHTTPBody: retains the NSData, which is live in this pool.
            unsafe {
                send::<_, ()>(configured.as_object(), sel!(c"setHTTPBody:"), (data,));
            }
        }
        let Some(session) = &self.session else {
            return Err(Error::Nil("NSURLSession"));
        };
        let selector =
            if download { sel!(c"downloadTaskWithRequest:") } else { sel!(c"dataTaskWithRequest:") };
        // SAFETY: dataTaskWithRequest/downloadTaskWithRequest return a live
        // autoreleased task of this session for the configured NSURLRequest.
        let raw: Obj = unsafe { send(session.as_object(), selector, (configured.as_object(),)) };
        // SAFETY: raw is nil or a live task, retained for cancellation.
        let task = unsafe { Id::<NSURLSessionTask>::retain(raw.cast()) }
            .ok_or(Error::Nil("NSURLSessionDataTask"))?;
        // SAFETY: taskIdentifier is NSUInteger.
        let task_id: usize = unsafe { send(task.as_object(), sel!(c"taskIdentifier"), ()) };
        if let Ok(mut shared) = self.shared.lock() {
            shared.active.insert(
                task_id,
                InFlight {
                    request: request.id,
                    deadline: Instant::now() + Duration::from_millis(u64::from(request.timeout)),
                    headed: false,
                    bytes: 0,
                    download,
                },
            );
        }
        self.tasks.insert(request.id, task.clone());
        // SAFETY: resume starts the suspended data task, doing I/O off-thread.
        unsafe {
            send::<_, ()>(task.as_object(), sel!(c"resume"), ());
        }
        Ok(())
    }
    fn ensure_session(&mut self) -> Result<(), Error> {
        if self.closed() {
            return Err(Error::Closed("the HTTP client"));
        }
        if self.session.is_some() {
            return Ok(());
        }
        let (class, offset) = delegate_class()?;
        // SAFETY: +new returns a +1 delegate with a zero-initialized pointer ivar.
        let raw: Obj = unsafe { send(class.as_object(), sel!(c"new"), ()) };
        // SAFETY: nil or owned +1.
        let delegate =
            unsafe { Id::<DesenHttpDelegate>::from_owned(raw.cast()) }.ok_or(Error::Nil("HTTP delegate"))?;
        let pointer = Box::into_raw(Box::new(self.shared.clone()));
        // SAFETY: registered ivar has pointer layout/alignment; the delegate owns
        // this Box until dealloc, including any callbacks after client drop.
        unsafe {
            raw.byte_offset(offset).cast::<*mut Arc<Mutex<Replies>>>().write(pointer);
        }
        let config_cls = ClassRef::get(c"NSURLSessionConfiguration")?;
        let session_cls = ClassRef::get(c"NSURLSession")?;
        // SAFETY: getters return live autoreleased Foundation objects; setters
        // take doubles or objects. Ephemeral cookies are private to this session.
        let configuration: Obj = unsafe {
            let configuration = send(config_cls.as_object(), sel!(c"ephemeralSessionConfiguration"), ());
            send::<_, ()>(configuration, sel!(c"setURLCache:"), (nil(),));
            send::<_, ()>(configuration, sel!(c"setURLCredentialStorage:"), (nil(),));
            send::<_, ()>(configuration, sel!(c"setTimeoutIntervalForRequest:"), (f64::INFINITY,));
            send::<_, ()>(configuration, sel!(c"setTimeoutIntervalForResource:"), (f64::INFINITY,));
            configuration
        };
        // SAFETY: sessionWithConfiguration:delegate:delegateQueue: retains its
        // configuration/delegate. nil queue selects Foundation's serial queue.
        let raw: Obj = unsafe {
            send(
                session_cls.as_object(),
                sel!(c"sessionWithConfiguration:delegate:delegateQueue:"),
                (configuration, delegate.as_object(), nil()),
            )
        };
        // SAFETY: raw is a live +0 NSURLSession or nil.
        self.session = unsafe { Id::<NSURLSession>::retain(raw.cast()) };
        if self.session.is_none() {
            return Err(Error::Nil("NSURLSession"));
        }
        self.delegate = Some(delegate);
        Ok(())
    }
    pub fn cancel(&mut self, request: u64) {
        if let Ok(mut shared) = self.shared.lock() {
            shared.cancel(request);
        }
        if let Some(task) = self.tasks.remove(&request) {
            // SAFETY: cancel is a no-argument NSURLSessionTask method.
            unsafe {
                send::<_, ()>(task.as_object(), sel!(c"cancel"), ());
            }
        }
    }
    pub fn pending(&self) -> bool {
        self.shared.lock().is_ok_and(|shared| {
            !shared.active.is_empty() || !shared.messages.is_empty() || !shared.downloads.is_empty()
        })
    }
    pub fn take(&mut self) -> Vec<Response> {
        let (expired, messages) = self
            .shared
            .lock()
            .map(|mut shared| {
                let expired = shared.expire(Instant::now());
                let messages = shared.messages.drain(..).collect::<Vec<_>>();
                (expired, messages)
            })
            .unwrap_or_default();
        for request in expired {
            if let Some(task) = self.tasks.remove(&request) {
                // SAFETY: this retained task belongs to this client.
                unsafe {
                    send::<_, ()>(task.as_object(), sel!(c"cancel"), ());
                }
            }
        }
        for response in &messages {
            if matches!(response.part, ResponsePart::End | ResponsePart::Error { .. }) {
                self.tasks.remove(&response.request);
            }
        }
        messages
    }
    pub fn take_downloads(&mut self) -> Vec<DownloadReply> {
        let replies = self
            .shared
            .lock()
            .map(|mut shared| shared.downloads.drain(..).collect::<Vec<_>>())
            .unwrap_or_default();
        for reply in &replies {
            if !matches!(reply.part, DownloadPart::Progress(_)) {
                self.tasks.remove(&reply.request);
            }
        }
        replies
    }
}
impl Drop for HttpClient {
    fn drop(&mut self) {
        drop(self.close());
    }
}

/// A started request as Foundation holds it, for the development checks.
#[cfg(feature = "native-tests")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Started {
    pub request: u64,
    /// Its answer is still waited for.
    pub active: bool,
    /// Its task's `NSURLSessionTaskState`: 0 is running.
    pub state: isize,
    /// The bytes its task received.
    pub received: i64,
}

#[cfg(feature = "native-tests")]
impl HttpClient {
    /// Every started request's task; Foundation is asked with no lock held.
    pub fn started(&self) -> Vec<Started> {
        let active: Vec<u64> =
            self.shared.lock().map(|s| s.active.values().map(|a| a.request).collect()).unwrap_or_default();
        self.tasks
            .iter()
            .map(|(&request, task)| {
                // SAFETY: `-state` returns NSInteger and
                // `-countOfBytesReceived` int64_t, on a live task.
                let (state, received) = unsafe {
                    (
                        send(task.as_object(), sel!(c"state"), ()),
                        send(task.as_object(), sel!(c"countOfBytesReceived"), ()),
                    )
                };
                Started { request, active: active.contains(&request), state, received }
            })
            .collect()
    }

    /// The session's delegate, which Foundation releases once an
    /// invalidated session has sent its last message: for a weak mark.
    pub fn delegate(&self) -> Option<*mut Object> {
        self.delegate.as_ref().map(|d| d.as_object())
    }
}

pub fn downloadable_url(source: &str) -> bool {
    checked_url(source).is_ok()
}

fn checked_url(source: &str) -> Result<Id<Object>, Error> {
    let url_cls = ClassRef::get(c"NSURL")?;
    let string = NSString::new(source)?;
    // SAFETY: URLWithString: returns a +0 NSURL or nil.
    let raw: Obj = unsafe { send(url_cls.as_object(), sel!(c"URLWithString:"), (string.as_object(),)) };
    // SAFETY: nil or a live NSURL.
    let url = unsafe { Id::<Object>::retain(raw) }.ok_or(Error::Nil("HTTP URL"))?;
    let property = |selector| {
        // SAFETY: NSURL's scheme/host/user/password getters return NSString/nil.
        unsafe { NSString::retained(send::<_, Obj>(url.as_object(), selector, ())) }
            .map(|s| s.to_string_lossy())
    };
    let scheme = property(sel!(c"scheme")).map(|scheme| scheme.to_ascii_lowercase());
    let host = property(sel!(c"host")).map(|host| host.to_ascii_lowercase());
    let local = matches!(host.as_deref(), Some("localhost" | "127.0.0.1" | "::1" | "[::1]"));
    if !(scheme.as_deref() == Some("https") || scheme.as_deref() == Some("http") && local)
        || host.as_ref().is_none_or(String::is_empty)
        || property(sel!(c"user")).is_some()
        || property(sel!(c"password")).is_some()
    {
        return Err(Error::Nil("HTTP requires HTTPS or loopback, without embedded credentials"));
    }
    Ok(url)
}

/// Clang's Apple block ABI header; the Foundation completion block remains
/// live for the duration of the delegate callback and is invoked once there.
#[repr(C)]
struct Block<T> {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: T,
}
#[derive(Clone, Copy)]
#[repr(transparent)]
struct Completion(*const c_void);
// SAFETY: Foundation uses the Objective-C block pointer encoding @?.
unsafe impl Encode for Completion {
    const ENCODING: &'static str = "@?";
}

fn delegate_class() -> Result<(ClassRef, isize), Error> {
    DELEGATE.get_or_init(register).clone()
}

/// Checks the delegate class every session gets against Foundation's
/// protocols: it adopts them, and each method has the encoding its
/// protocol declares. The class needs the shell's UI framework loaded
/// (see `register`), so each shell's tests run this where it is.
pub fn check_delegate() -> Result<(), String> {
    let (class, _) = delegate_class().map_err(|error| error.to_string())?;
    const PROTOCOLS: [&CStr; 3] =
        [c"NSURLSessionDataDelegate", c"NSURLSessionTaskDelegate", c"NSURLSessionDownloadDelegate"];
    if let Some(missing) = PROTOCOLS.iter().find(|protocol| !class.conforms_to(protocol)) {
        return Err(format!("the delegate does not adopt {missing:?}"));
    }
    for method in methods().into_iter().filter(|method| method.sel != c"dealloc") {
        let expected = PROTOCOLS
            .iter()
            .flat_map(|protocol| [(protocol, false), (protocol, true)])
            .find_map(|(protocol, required)| protocol_method_types(protocol, method.sel, required))
            .ok_or_else(|| format!("no protocol declares {:?}", method.sel))?;
        if method.types != strip_offsets(&expected) {
            return Err(format!("{:?} is {} where its protocol has {expected}", method.sel, method.types));
        }
    }
    Ok(())
}

fn methods() -> Vec<Method> {
    vec![
        method(c"dealloc", dealloc as extern "C" fn(Obj, Sel)),
        method(
            c"URLSession:dataTask:didReceiveResponse:completionHandler:",
            head as extern "C" fn(Obj, Sel, Obj, Obj, Obj, Completion),
        ),
        method(c"URLSession:dataTask:didReceiveData:", chunk as extern "C" fn(Obj, Sel, Obj, Obj, Obj)),
        method(
            c"URLSession:downloadTask:didWriteData:totalBytesWritten:totalBytesExpectedToWrite:",
            download_progress as extern "C" fn(Obj, Sel, Obj, Obj, i64, i64, i64),
        ),
        method(
            c"URLSession:downloadTask:didFinishDownloadingToURL:",
            download_finished as extern "C" fn(Obj, Sel, Obj, Obj, Obj),
        ),
        method(c"URLSession:task:didCompleteWithError:", complete as extern "C" fn(Obj, Sel, Obj, Obj, Obj)),
        method(
            c"URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:",
            redirect as extern "C" fn(Obj, Sel, Obj, Obj, Obj, Obj, Completion),
        ),
        method(
            c"URLSession:task:didReceiveChallenge:completionHandler:",
            challenge as extern "C" fn(Obj, Sel, Obj, Obj, Obj, Completion),
        ),
    ]
}
fn register() -> Result<(ClassRef, isize), Error> {
    let mut builder = ClassBuilder::new(c"DesenHttpDelegate", ClassRef::get(c"NSObject")?)?;
    builder.add_ivar::<*mut c_void>(STATE_IVAR)?;
    // DataDelegate inherits TaskDelegate; adding its parent again is rejected
    // by class_addProtocol because the class already conforms to it.
    builder.add_protocol(c"NSURLSessionDataDelegate")?;
    // The runtime knows a protocol once a loaded image refers to it:
    // Foundation alone does not refer to the download delegate's; the UI
    // framework every shell links does (AppKit, UIKit).
    builder.add_protocol(c"NSURLSessionDownloadDelegate")?;
    for method in methods() {
        // SAFETY: IMP signatures match Foundation's delegate declarations;
        // runtime protocol encodings are checked by the test below.
        unsafe {
            builder.add_method(&method)?;
        }
    }
    let class = builder.register();
    Ok((class, ivar_offset(class, STATE_IVAR)?))
}
fn shared(this: Obj) -> Option<Arc<Mutex<Replies>>> {
    let (_, offset) = delegate_class().ok()?;
    // SAFETY: callbacks run only while the delegate is live. Its pointer ivar
    // is initialized before the session gets it and freed only in dealloc.
    let raw = unsafe { this.byte_offset(offset).cast::<*mut Arc<Mutex<Replies>>>().read() };
    if raw.is_null() {
        None
    } else {
        // SAFETY: live owned Box of Arc; cloning retains it through this call.
        Some(unsafe { (*raw).clone() })
    }
}
fn task_id(task: Obj) -> usize {
    // SAFETY: the delegate receives a live NSURLSessionTask.
    unsafe { send(task, sel!(c"taskIdentifier"), ()) }
}
extern "C" fn dealloc(this: Obj, _: Sel) {
    if let Ok((_, offset)) = delegate_class() {
        // SAFETY: delegate owns exactly one Box; dealloc runs once and no
        // callbacks can access this object afterwards.
        let raw = unsafe { this.byte_offset(offset).cast::<*mut Arc<Mutex<Replies>>>().read() };
        if !raw.is_null() {
            // SAFETY: restores the unique Box allocated by ensure_session.
            unsafe {
                drop(Box::from_raw(raw));
            }
        }
    }
    if let Ok(parent) = ClassRef::get(c"NSObject") {
        // SAFETY: continuing deallocation once in the superclass.
        unsafe {
            send_super::<_, ()>(this, parent, sel!(c"dealloc"), ());
        }
    }
}
extern "C" fn head(this: Obj, _: Sel, _: Obj, task: Obj, response: Obj, completion: Completion) {
    let mut accepted = false;
    if let Some(shared) = shared(this)
        && let Ok(mut shared) = shared.lock()
    {
        let id = task_id(task);
        if shared.active.get(&id).is_some_and(|active| Instant::now() >= active.deadline) {
            shared.terminal(id, ResponsePart::Error { reason: NetworkFailure::Timeout });
        } else if !shared.closed && shared.active.contains_key(&id) {
            match response_head(response) {
                Some((status, headers)) => {
                    if let Some(active) = shared.active.get_mut(&id) {
                        active.headed = true;
                        let request = active.request;
                        shared
                            .messages
                            .push_back(Response { request, part: ResponsePart::Head { status, headers } });
                        accepted = true;
                    }
                }
                None => shared.terminal(id, ResponsePart::Error { reason: NetworkFailure::Network }),
            }
        }
    }
    // SAFETY: Foundation provided this non-null completion block with a
    // NSUInteger NSURLSessionResponseDisposition argument; invoke exactly once.
    unsafe {
        let block = completion.0.cast::<Block<extern "C" fn(*const c_void, usize)>>();
        ((*block).invoke)(completion.0, usize::from(accepted));
    }
}
fn response_head(response: Obj) -> Option<(u16, Vec<Header>)> {
    let class = ClassRef::get(c"NSHTTPURLResponse").ok()?;
    // SAFETY: response is live; isKindOfClass takes Class and returns BOOL.
    if !bool_of(unsafe { send::<_, BOOL>(response, sel!(c"isKindOfClass:"), (class.as_ptr(),)) }) {
        return None;
    }
    // SAFETY: verified NSHTTPURLResponse getter signatures.
    let (status, length, fields): (isize, i64, Obj) = unsafe {
        (
            send(response, sel!(c"statusCode"), ()),
            send(response, sel!(c"expectedContentLength"), ()),
            send(response, sel!(c"allHeaderFields"), ()),
        )
    };
    if length > RESPONSE_LIMIT as i64 {
        return None;
    }
    // SAFETY: NSDictionary allKeys returns NSArray, whose count/index getters
    // are used within its live autorelease pool with indices less than count.
    let keys: Obj = unsafe { send(fields, sel!(c"allKeys"), ()) };
    // SAFETY: keys is the live NSArray just returned by NSDictionary.
    let count: usize = unsafe { send(keys, sel!(c"count"), ()) };
    let mut headers = Vec::with_capacity(count.min(1024));
    let mut bytes = 0usize;
    for index in 0..count {
        // SAFETY: keys are NSStrings in the HTTP header dictionary. Values are
        // converted by description to NSString, both retained for conversion.
        let (name, value) = unsafe {
            let name: Obj = send(keys, sel!(c"objectAtIndex:"), (index,));
            let value: Obj = send(fields, sel!(c"objectForKey:"), (name,));
            (NSString::retained(name)?, NSString::retained(send::<_, Obj>(value, sel!(c"description"), ()))?)
        };
        let header = Header { name: name.to_string_lossy(), value: value.to_string_lossy() };
        bytes = bytes.checked_add(header.name.len() + header.value.len())?;
        if bytes > RESPONSE_LIMIT {
            return None;
        }
        headers.push(header);
    }
    Some((u16::try_from(status).ok()?, headers))
}
extern "C" fn chunk(this: Obj, _: Sel, _: Obj, task: Obj, data: Obj) {
    let Some(shared) = shared(this) else { return };
    let Ok(mut shared) = shared.lock() else { return };
    let id = task_id(task);
    if shared.closed || !shared.active.contains_key(&id) {
        return;
    }
    // SAFETY: didReceiveData supplies a live NSData, whose getters expose
    // its bytes for the duration of this callback.
    let length: usize = unsafe { send(data, sel!(c"length"), ()) };
    let accepted = shared.active.get_mut(&id).is_some_and(|active| active.accept_chunk(length));
    if !accepted {
        shared.terminal(id, ResponsePart::Error { reason: NetworkFailure::Network });
        drop(shared);
        // SAFETY: cancel the live task after releasing the mutex.
        unsafe {
            send::<_, ()>(task, sel!(c"cancel"), ());
        }
        return;
    }
    let bytes = if length == 0 {
        Vec::new()
    } else {
        // SAFETY: NSData owns length initialized bytes, copied before returning.
        let pointer: *const c_void = unsafe { send(data, sel!(c"bytes"), ()) };
        // SAFETY: NSData bytes/length remain live through this callback.
        unsafe { std::slice::from_raw_parts(pointer.cast::<u8>(), length) }.to_vec()
    };
    if let Some(active) = shared.active.get(&id) {
        let request = active.request;
        shared.messages.push_back(Response { request, part: ResponsePart::Chunk { bytes } });
    }
}
extern "C" fn download_progress(this: Obj, _: Sel, _: Obj, task: Obj, _: i64, written: i64, expected: i64) {
    let Some(shared) = shared(this) else { return };
    let Ok(mut shared) = shared.lock() else { return };
    let id = task_id(task);
    if shared.closed {
        return;
    }
    let Some(active) = shared.active.get_mut(&id).filter(|active| active.download) else { return };
    active.headed = true;
    if written < 0 || expected <= 0 {
        return;
    }
    let request = active.request;
    let progress = (written as f64 / expected as f64).clamp(0.0, 1.0);
    shared
        .downloads
        .retain(|reply| reply.request != request || !matches!(reply.part, DownloadPart::Progress(_)));
    shared.downloads.push_back(DownloadReply { request, part: DownloadPart::Progress(progress) });
}
extern "C" fn download_finished(this: Obj, _: Sel, _: Obj, task: Obj, location: Obj) {
    let Some(shared) = shared(this) else { return };
    let id = task_id(task);
    let live = shared
        .lock()
        .is_ok_and(|shared| !shared.closed && shared.active.get(&id).is_some_and(|active| active.download));
    if !live {
        return;
    }
    // SAFETY: Foundation supplies a download task and a live file NSURL; the
    // response status and path getters have their Foundation signatures.
    let (status, path) = unsafe {
        let response: Obj = send(task, sel!(c"response"), ());
        let status: isize = send(response, sel!(c"statusCode"), ());
        let path = NSString::retained(send::<_, Obj>(location, sel!(c"path"), ()))
            .map(|path| PathBuf::from(path.to_string_lossy()));
        (status, path)
    };
    let retained = path.and_then(|path| {
        if !(200..300).contains(&status) {
            return None;
        }
        let file = path.file_name()?.to_string_lossy();
        let retained = path.with_file_name(format!("{file}.desen-{}-{id}", std::process::id()));
        // Foundation removes its file after this callback. Move it beside that
        // file before returning; the save worker copies to the granted folder.
        std::fs::rename(path, &retained).ok()?;
        Some(retained)
    });
    if let Ok(mut shared) = shared.lock() {
        if let Some(path) = retained {
            if !shared.closed
                && let Some(active) = shared.active.remove(&id)
            {
                shared
                    .downloads
                    .push_back(DownloadReply { request: active.request, part: DownloadPart::File(path) });
            } else {
                let _ = std::fs::remove_file(path);
            }
        } else {
            shared.terminal(id, ResponsePart::Error { reason: NetworkFailure::Network });
        }
    } else if let Some(path) = retained {
        let _ = std::fs::remove_file(path);
    }
}
extern "C" fn complete(this: Obj, _: Sel, _: Obj, task: Obj, error: Obj) {
    let Some(shared) = shared(this) else { return };
    let Ok(mut shared) = shared.lock() else { return };
    let id = task_id(task);
    if shared.closed {
        return;
    }
    let part = if error.is_null() {
        ResponsePart::End
    } else {
        // SAFETY: non-null NSError code getter returns NSInteger.
        let code: isize = unsafe { send(error, sel!(c"code"), ()) };
        let before_head = shared.active.get(&id).is_some_and(|active| !active.headed);
        ResponsePart::Error {
            reason: if code == -1001 && before_head {
                NetworkFailure::Timeout
            } else {
                NetworkFailure::Network
            },
        }
    };
    shared.terminal(id, part);
}
fn same_origin(task: Obj, request: Obj) -> bool {
    // SAFETY: Foundation supplies live task/request objects; URL, scheme, host
    // and port are their declared object getters. NSNumber unsignedIntegerValue
    // is used only for non-null ports.
    unsafe {
        let original: Obj = send(task, sel!(c"originalRequest"), ());
        let left: Obj = send(original, sel!(c"URL"), ());
        let right: Obj = send(request, sel!(c"URL"), ());
        let origin = |url: Obj| -> Option<(String, String, usize)> {
            let scheme = NSString::retained(send::<_, Obj>(url, sel!(c"scheme"), ()))?
                .to_string_lossy()
                .to_ascii_lowercase();
            let host = NSString::retained(send::<_, Obj>(url, sel!(c"host"), ()))?.to_string_lossy();
            let port: Obj = send(url, sel!(c"port"), ());
            let port = if port.is_null() {
                if scheme == "https" { 443 } else { 80 }
            } else {
                send(port, sel!(c"unsignedIntegerValue"), ())
            };
            Some((scheme, host.to_ascii_lowercase(), port))
        };
        let source = origin(left);
        source.is_some() && source == origin(right)
    }
}
extern "C" fn redirect(this: Obj, _: Sel, _: Obj, task: Obj, _: Obj, request: Obj, completion: Completion) {
    let live = shared(this).is_some_and(|shared| {
        shared.lock().is_ok_and(|shared| {
            !shared.closed && shared.active.get(&task_id(task)).is_some_and(|active| !active.download)
        })
    });
    let allowed = live && same_origin(task, request);
    // Binding requests keep redirects inside their explicit origin. Downloads
    // reject redirects, so no redirected request can add cookies or a referrer.
    if !allowed
        && let Some(shared) = shared(this)
        && let Ok(mut shared) = shared.lock()
    {
        shared.terminal(task_id(task), ResponsePart::Error { reason: NetworkFailure::Network });
    }
    // SAFETY: Foundation redirect completion takes nullable NSURLRequest and
    // retains the accepted request before this callback returns.
    unsafe {
        let block = completion.0.cast::<Block<extern "C" fn(*const c_void, Obj)>>();
        ((*block).invoke)(completion.0, if allowed { request } else { nil() });
    }
}

extern "C" fn challenge(_: Obj, _: Sel, _: Obj, _: Obj, challenge: Obj, completion: Completion) {
    // SAFETY: challenge.protectionSpace.authenticationMethod are NSString getters.
    let method = unsafe {
        let space: Obj = send(challenge, sel!(c"protectionSpace"), ());
        NSString::retained(send::<_, Obj>(space, sel!(c"authenticationMethod"), ()))
    }
    .map(|value| value.to_string_lossy());
    let disposition =
        if method.as_deref() == Some("NSURLAuthenticationMethodServerTrust") { 1usize } else { 2usize };
    // SAFETY: Foundation authentication completion takes disposition and
    // nullable NSURLCredential. Default trust handling preserves native TLS.
    unsafe {
        let block = completion.0.cast::<Block<extern "C" fn(*const c_void, usize, Obj)>>();
        ((*block).invoke)(completion.0, disposition, nil());
    }
}

#[cfg(test)]
mod tests {
    use super::super::objc::autoreleasepool;
    use super::*;

    #[test]
    fn only_head_wait_expires_and_cancel_removes_queued_and_late_replies() {
        let now = Instant::now();
        let mut replies = Replies::default();
        replies
            .active
            .insert(1, InFlight { request: 10, deadline: now, headed: false, bytes: 0, download: false });
        replies
            .active
            .insert(2, InFlight { request: 20, deadline: now, headed: true, bytes: 0, download: false });
        assert_eq!(replies.expire(now), [10]);
        assert!(replies.active.contains_key(&2), "a response body has no deadline");
        replies.cancel(10);
        replies.terminal(1, ResponsePart::End);
        assert!(replies.messages.is_empty(), "cancelled request has no late terminal message");
        replies.terminal(2, ResponsePart::End);
        assert_eq!(replies.messages.len(), 1);
    }
    #[test]
    fn response_byte_budget_counts_all_chunks_and_rejects_before_head() {
        let mut active =
            InFlight { request: 1, deadline: Instant::now(), headed: false, bytes: 0, download: false };
        assert!(!active.accept_chunk(1));
        active.headed = true;
        assert!(active.accept_chunk(RESPONSE_LIMIT - 1));
        assert!(!active.accept_chunk(1), "separately small chunks cannot exceed the total byte budget");
        assert!(!active.accept_chunk(usize::MAX), "byte counting cannot wrap around");
    }
    #[test]
    fn downloads_follow_the_transport_policy_and_cancellation_releases_retained_files() {
        autoreleasepool(|| {
            for url in [
                "http://example.com/file",
                "http://localhost.evil/file",
                "http://127.0.0.1.evil/file",
                "file:///tmp/file",
                "https://user@example.com/file",
                "http://user@127.0.0.1/file",
                "http://@127.0.0.1/file",
            ] {
                assert!(!downloadable_url(url));
            }
            for url in [
                "https://example.com/file.zip",
                "http://127.0.0.1:8000/file",
                "http://localhost:8000/file",
                "http://[::1]:8000/file",
            ] {
                assert!(downloadable_url(url));
            }
        });
        let path = std::env::temp_dir().join(format!("desen-cancel-download-{}", std::process::id()));
        std::fs::write(&path, b"bytes").unwrap();
        let mut replies = Replies::default();
        replies.downloads.push_back(DownloadReply { request: 7, part: DownloadPart::File(path.clone()) });
        replies.cancel(7);
        assert!(replies.downloads.is_empty());
        assert!(!path.exists());
    }
    #[test]
    #[ignore = "requires the existing port-8000 server and DESEN_HTTP_TEST_URL"]
    fn native_http_reads_the_existing_local_server_off_thread() {
        let url = std::env::var("DESEN_HTTP_TEST_URL").expect("the existing server URL");
        autoreleasepool(|| {
            let mut client = HttpClient::default();
            let _ = client.send(HttpRequest {
                id: 900,
                method: HttpMethod::Get,
                url,
                headers: Vec::new(),
                body: None,
                credentials: Vec::new(),
                cookies: false,
                stream: None,
                timeout: 2000,
            });
            let until = Instant::now() + Duration::from_secs(5);
            let mut responses = Vec::new();
            while client.pending() && Instant::now() < until {
                responses.extend(client.take());
                std::thread::sleep(Duration::from_millis(5));
            }
            responses.extend(client.take());
            assert!(
                responses
                    .iter()
                    .any(|response| matches!(response.part, ResponsePart::Head { status: 200, .. })),
                "{responses:?}"
            );
            assert!(
                responses.iter().any(
                    |response| matches!(&response.part, ResponsePart::Chunk { bytes } if !bytes.is_empty())
                ),
                "{responses:?}"
            );
            assert!(responses.iter().any(|response| response.part == ResponsePart::End), "{responses:?}");
            assert!(!client.pending());
        });
    }

    #[test]
    fn a_closed_client_keeps_nothing_and_starts_nothing() {
        let path = std::env::temp_dir().join(format!("desen-closed-download-{}", std::process::id()));
        std::fs::write(&path, b"bytes").unwrap();
        let mut client = HttpClient::default();
        {
            let mut shared = client.shared.lock().unwrap();
            shared.messages.push_back(Response { request: 1, part: ResponsePart::End });
            shared.downloads.push_back(DownloadReply { request: 2, part: DownloadPart::File(path.clone()) });
            shared.active.insert(
                3,
                InFlight { request: 3, deadline: Instant::now(), headed: true, bytes: 0, download: false },
            );
        }
        drop(client.close());
        assert!(!client.pending(), "no reply, download or task is kept");
        assert!(client.take().is_empty() && client.take_downloads().is_empty());
        assert!(!path.exists(), "a queued downloaded file is removed");
        autoreleasepool(|| {
            let request = HttpRequest {
                id: 4,
                method: HttpMethod::Get,
                url: "http://127.0.0.1:8000/closed".into(),
                headers: Vec::new(),
                body: None,
                credentials: Vec::new(),
                cookies: false,
                stream: None,
                timeout: 0,
            };
            assert!(matches!(client.send(request), Err(Error::Closed(_))));
            assert!(matches!(client.download(5, "https://example.com/file".into()), Err(Error::Closed(_))));
            assert!(matches!(client.ensure_session(), Err(Error::Closed(_))));
        });
        assert!(client.session.is_none() && client.tasks.is_empty(), "nothing started again");
        assert!(!client.pending(), "a refused request queues no error reply");
        drop(client.close());
        assert!(client.shared.lock().unwrap().closed, "a second close keeps it closed");
    }

    #[test]
    fn urls_use_native_https_and_only_loopback_plain_http() {
        autoreleasepool(|| {
            assert!(checked_url("https://example.com/path").is_ok());
            assert!(checked_url("http://127.0.0.1:8000/path").is_ok());
            assert!(checked_url("http://example.com/path").is_err());
            assert!(checked_url("https://user:secret@example.com/path").is_err());
        });
    }
}
