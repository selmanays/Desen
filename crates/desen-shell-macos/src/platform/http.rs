//! HTTP byte transport (09 §4.6, §5.4). Foundation performs the network IO;
//! its serial main queue feeds the shell's ordinary response-message path.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::{CStr, c_void};
use std::rc::Rc;
use std::sync::OnceLock;

use desen_frame::{
    Header, HttpBody, HttpMethod, HttpRequest, HttpStream, NetworkFailure, Response, ResponsePart,
};

use super::ffi::{BOOL, Object};
use super::foundation::{NSArray, NSRunLoop, NSString, NSTimer};
use super::objc::{
    ClassBuilder, ClassRef, Encode, Error, Id, MainThread, Message, Sel, bool_of, ivar_offset, method, nil,
    sel, send, send_super, to_bool,
};

const STATE_IVAR: &CStr = c"desenHttpState";
type Sink = Rc<dyn Fn(Response)>;

struct Parameters<'a> {
    url: &'a str,
    method: HttpMethod,
    headers: &'a [Header],
    body: Option<&'a HttpBody>,
    cookies: bool,
    stream: Option<HttpStream>,
    timeout: Option<u32>,
    redirects: bool,
    https_only: bool,
}

struct Entry {
    request: u64,
    task: Id<Object>,
    timer: Option<Id<NSTimer>>,
    headed: bool,
    redirects: bool,
}

impl Entry {
    fn stop(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.invalidate();
        }
        // SAFETY: this is a retained NSURLSessionTask on the main queue.
        unsafe { send::<_, ()>(self.task.as_ptr(), sel!(c"cancel"), ()) };
    }
}

struct State {
    entries: RefCell<BTreeMap<usize, Entry>>,
    sink: RefCell<Option<Sink>>,
}

impl State {
    fn emit(&self, request: u64, part: ResponsePart) {
        let sink = self.sink.borrow().clone();
        if let Some(sink) = sink {
            sink(Response { request, part });
        }
    }

    fn finish(&self, task: usize, part: ResponsePart) {
        // Remove before cancelling: any callback nested in cancellation is late.
        let entry = self.entries.borrow_mut().remove(&task);
        if let Some(mut entry) = entry {
            entry.stop();
            self.emit(entry.request, part);
        }
    }
}

/// One running engine's requests and cookie jar. Dropping the transport
/// detaches its receiver before invalidating the session and its tasks.
pub struct HttpTransport {
    session: Id<Object>,
    delegate: Id<Object>,
    state: Rc<State>,
}

impl HttpTransport {
    pub fn new(_mt: MainThread, respond: impl Fn(Response) + 'static) -> Result<Self, Error> {
        let (class, offset) = delegate_class()?;
        let state = Rc::new(State {
            entries: RefCell::new(BTreeMap::new()),
            sink: RefCell::new(Some(Rc::new(respond))),
        });
        // SAFETY: NSObject's +new returns +1; our ivar is zero-filled.
        let delegate = unsafe {
            let ptr: *mut Object = send(class.as_object(), sel!(c"new"), ());
            Id::from_owned(ptr)
        }
        .ok_or(Error::Nil("+[DesenHttpDelegate new]"))?;
        // SAFETY: the new delegate owns this pointer-sized ivar until dealloc.
        unsafe {
            delegate
                .as_ptr()
                .cast::<u8>()
                .offset(offset)
                .cast::<*mut Rc<State>>()
                .write(Box::into_raw(Box::new(state.clone())))
        };
        let config_class = ClassRef::get(c"NSURLSessionConfiguration")?;
        // SAFETY: +ephemeralSessionConfiguration returns a live configuration;
        // each transport gets an in-memory cookie jar of its own, never the OS jar.
        let config: *mut Object =
            unsafe { send(config_class.as_object(), sel!(c"ephemeralSessionConfiguration"), ()) };
        if config.is_null() {
            return Err(Error::Nil("+[NSURLSessionConfiguration ephemeralSessionConfiguration]"));
        }
        // SAFETY: Foundation's setters take their declared object/double types.
        // Platform timeouts do not match the protocol's head-only deadline;
        // the per-request timer below owns that deadline instead.
        unsafe {
            send::<_, ()>(config, sel!(c"setURLCache:"), (nil(),));
            send::<_, ()>(config, sel!(c"setURLCredentialStorage:"), (nil(),));
            send::<_, ()>(config, sel!(c"setRequestCachePolicy:"), (1usize,));
            send::<_, ()>(config, sel!(c"setTimeoutIntervalForRequest:"), (f64::MAX,));
            send::<_, ()>(config, sel!(c"setTimeoutIntervalForResource:"), (f64::MAX,));
        }
        let queue_class = ClassRef::get(c"NSOperationQueue")?;
        // SAFETY: +mainQueue is serial; all delegates and timers access Rc state
        // on the process main thread, including session invalidation callbacks.
        let queue: *mut Object = unsafe { send(queue_class.as_object(), sel!(c"mainQueue"), ()) };
        let session_class = ClassRef::get(c"NSURLSession")?;
        // SAFETY: the configuration, delegate and queue are live. The session
        // retains them; the returned session is +0 and is retained here.
        let session = unsafe {
            let ptr: *mut Object = send(
                session_class.as_object(),
                sel!(c"sessionWithConfiguration:delegate:delegateQueue:"),
                (config, delegate.as_ptr(), queue),
            );
            Id::retain(ptr)
        }
        .ok_or(Error::Nil("+[NSURLSession sessionWithConfiguration:delegate:delegateQueue:]"))?;
        Ok(Self { session, delegate, state })
    }

    /// Starts a request; rejects malformed or unavailable transports with
    /// the protocol's network error rather than leaving a request unanswered.
    pub fn start(&self, request: HttpRequest) {
        if self.state.sink.borrow().is_none() {
            return;
        }
        self.cancel(request.id);
        let parameters = Parameters {
            url: &request.url,
            method: request.method,
            headers: &request.headers,
            body: request.body.as_ref(),
            cookies: request.cookies,
            stream: request.stream,
            timeout: Some(request.timeout),
            redirects: true,
            https_only: false,
        };
        if let Err(_error) = self.begin(request.id, &parameters) {
            self.state.emit(request.id, ResponsePart::Error { reason: NetworkFailure::Network });
        }
    }

    /// A save download has no language-level head deadline and does not
    /// follow redirects to an origin the engine has not authorized.
    pub fn download(&self, id: u64, url: String) {
        if self.state.sink.borrow().is_none() {
            return;
        }
        self.cancel(id);
        let parameters = Parameters {
            url: &url,
            method: HttpMethod::Get,
            headers: &[],
            body: None,
            cookies: false,
            stream: None,
            timeout: None,
            redirects: false,
            https_only: true,
        };
        if self.begin(id, &parameters).is_err() {
            self.state.emit(id, ResponsePart::Error { reason: NetworkFailure::Network });
        }
    }

    fn begin(&self, request_id: u64, request: &Parameters<'_>) -> Result<(), Error> {
        if matches!(request.stream, Some(HttpStream::WebSocket))
            || matches!(request.body, Some(HttpBody::Multipart(_)))
        {
            return Err(Error::Unavailable("WebSocket or multipart transport"));
        }
        let url = url(request.url)?;
        if request.https_only
            && !string_property(url.as_ptr(), sel!(c"scheme"))
                .is_some_and(|s| s.eq_ignore_ascii_case("https"))
        {
            return Err(Error::Unavailable("HTTPS media URL"));
        }
        let class = ClassRef::get(c"NSMutableURLRequest")?;
        // SAFETY: +requestWithURL: returns a mutable request for a valid NSURL.
        let raw: *mut Object = unsafe { send(class.as_object(), sel!(c"requestWithURL:"), (url.as_ptr(),)) };
        if raw.is_null() {
            return Err(Error::Nil("+[NSMutableURLRequest requestWithURL:]"));
        }
        let method = NSString::new(match request.method {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
            HttpMethod::Put => "PUT",
            HttpMethod::Patch => "PATCH",
            HttpMethod::Delete => "DELETE",
        })?;
        // SAFETY: these setters take NSString/BOOL/NSUInteger/NSTimeInterval.
        unsafe {
            send::<_, ()>(raw, sel!(c"setHTTPMethod:"), (method.as_object(),));
            send::<_, ()>(raw, sel!(c"setHTTPShouldHandleCookies:"), (to_bool(request.cookies),));
            send::<_, ()>(raw, sel!(c"setCachePolicy:"), (1usize,));
            send::<_, ()>(raw, sel!(c"setTimeoutInterval:"), (f64::MAX,));
        }
        for header in request.headers {
            if !valid_header(header) {
                return Err(Error::Unavailable("invalid HTTP header"));
            }
            let name = NSString::new(&header.name)?;
            let value = NSString::new(&header.value)?;
            // SAFETY: names are HTTP tokens; values contain no line separators.
            unsafe {
                send::<_, ()>(
                    raw,
                    sel!(c"setValue:forHTTPHeaderField:"),
                    (value.as_object(), name.as_object()),
                )
            };
        }
        // No credential store is implemented yet: absent slots add no header.
        if let Some(HttpBody::Bytes(bytes)) = &request.body {
            let data = data(bytes)?;
            // SAFETY: -setHTTPBody: copies the live NSData.
            unsafe { send::<_, ()>(raw, sel!(c"setHTTPBody:"), (data.as_ptr(),)) };
        }
        // SAFETY: this session owns the returned +0 data task; retain it while
        // registered. It is suspended, so no delegate callback precedes insertion.
        let task = unsafe {
            let ptr: *mut Object = send(self.session.as_ptr(), sel!(c"dataTaskWithRequest:"), (raw,));
            Id::retain(ptr)
        }
        .ok_or(Error::Nil("-[NSURLSession dataTaskWithRequest:]"))?;
        let id = task_id(task.as_ptr());
        let timer = match request.timeout.map(|ms| deadline(ms, id, self.delegate.as_ptr())).transpose() {
            Ok(timer) => timer,
            Err(error) => {
                // SAFETY: a suspended task must not survive a failed setup.
                unsafe { send::<_, ()>(task.as_ptr(), sel!(c"cancel"), ()) };
                return Err(error);
            }
        };
        self.state.entries.borrow_mut().insert(
            id,
            Entry {
                request: request_id,
                task: task.clone(),
                timer,
                headed: false,
                redirects: request.redirects,
            },
        );
        // SAFETY: the task is suspended and registered, on the main thread.
        unsafe { send::<_, ()>(task.as_ptr(), sel!(c"resume"), ()) };
        Ok(())
    }

    /// Suppresses callbacks before asking Foundation to cancel.
    pub fn cancel(&self, request: u64) {
        let task =
            self.state.entries.borrow().iter().find_map(|(task, e)| (e.request == request).then_some(*task));
        if let Some(task) = task {
            let entry = self.state.entries.borrow_mut().remove(&task);
            if let Some(mut entry) = entry {
                entry.stop();
            }
        }
    }
}

impl HttpTransport {
    pub fn detach(&self) {
        self.state.sink.borrow_mut().take();
        let entries = std::mem::take(&mut *self.state.entries.borrow_mut());
        for mut entry in entries.into_values() {
            entry.stop();
        }
        // SAFETY: the session is retained and main-thread owned. This breaks
        // NSURLSession's retained-delegate cycle; late callbacks see no receiver.
        unsafe { send::<_, ()>(self.session.as_ptr(), sel!(c"invalidateAndCancel"), ()) };
    }
}

impl Drop for HttpTransport {
    fn drop(&mut self) {
        self.detach();
    }
}

fn valid_header(header: &Header) -> bool {
    !header.name.is_empty()
        && header.name.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
        && !header.value.contains(['\r', '\n', '\0'])
}

fn url(value: &str) -> Result<Id<Object>, Error> {
    let text = NSString::new(value)?;
    let class = ClassRef::get(c"NSURL")?;
    // SAFETY: +URLWithString: parses a live NSString and returns +0 or nil.
    let url = unsafe {
        let ptr: *mut Object = send(class.as_object(), sel!(c"URLWithString:"), (text.as_object(),));
        Id::retain(ptr)
    }
    .ok_or(Error::Unavailable("invalid HTTP URL"))?;
    let scheme = string_property(url.as_ptr(), sel!(c"scheme")).unwrap_or_default().to_ascii_lowercase();
    let host = string_property(url.as_ptr(), sel!(c"host")).unwrap_or_default().to_ascii_lowercase();
    if !host.is_empty()
        && (scheme == "https"
            || (scheme == "http" && matches!(host.as_str(), "localhost" | "127.0.0.1" | "[::1]" | "::1")))
    {
        Ok(url)
    } else {
        Err(Error::Unavailable("HTTP URL scheme or host"))
    }
}

fn string_property(object: *mut Object, property: Sel) -> Option<String> {
    // SAFETY: callers use object properties declared to return NSString or nil.
    unsafe { NSString::retained(send::<_, *mut Object>(object, property, ())) }.map(|s| s.to_string_lossy())
}

fn data(bytes: &[u8]) -> Result<Id<Object>, Error> {
    let class = ClassRef::get(c"NSData")?;
    // SAFETY: +dataWithBytes:length: copies exactly the readable slice.
    unsafe {
        let ptr: *mut Object = send(
            class.as_object(),
            sel!(c"dataWithBytes:length:"),
            (bytes.as_ptr().cast::<c_void>(), bytes.len()),
        );
        Id::retain(ptr)
    }
    .ok_or(Error::Nil("+[NSData dataWithBytes:length:]"))
}

fn task_id(task: *mut Object) -> usize {
    // SAFETY: each caller holds a live NSURLSessionTask.
    unsafe { send(task, sel!(c"taskIdentifier"), ()) }
}

fn deadline(ms: u32, task: usize, delegate: *mut Object) -> Result<Id<NSTimer>, Error> {
    let number = ClassRef::get(c"NSNumber")?;
    let timers = ClassRef::get(c"NSTimer")?;
    // SAFETY: NSNumber stores the task identifier; the timer retains its info
    // and delegate until firing/invalidation. The selector takes the timer.
    let timer = unsafe {
        let info: *mut Object = send(number.as_object(), sel!(c"numberWithUnsignedInteger:"), (task,));
        let ptr: *mut Object = send(
            timers.as_object(),
            sel!(c"timerWithTimeInterval:target:selector:userInfo:repeats:"),
            (f64::from(ms) / 1000.0, delegate, sel!(c"desenHttpDeadline:"), info, to_bool(false)),
        );
        Id::<NSTimer>::retain(ptr.cast())
    }
    .ok_or(Error::Nil("+[NSTimer timerWithTimeInterval:…]"))?;
    NSRunLoop::main()?.add_common(&timer);
    Ok(timer)
}

static DELEGATE: OnceLock<Result<(ClassRef, isize), Error>> = OnceLock::new();

fn delegate_class() -> Result<(ClassRef, isize), Error> {
    DELEGATE
        .get_or_init(|| {
            let mut class = ClassBuilder::new(c"DesenHttpDelegate", ClassRef::get(c"NSObject")?)?;
            class.add_ivar::<*mut c_void>(STATE_IVAR)?;
            class.add_protocol(c"NSURLSessionDataDelegate")?;
            for method in [
                method(
                    c"URLSession:dataTask:didReceiveResponse:completionHandler:",
                    head as extern "C" fn(
                        *mut Object,
                        Sel,
                        *mut Object,
                        *mut Object,
                        *mut Object,
                        Disposition,
                    ),
                ),
                method(
                    c"URLSession:dataTask:didReceiveData:",
                    chunk as extern "C" fn(*mut Object, Sel, *mut Object, *mut Object, *mut Object),
                ),
                method(
                    c"URLSession:task:didCompleteWithError:",
                    complete as extern "C" fn(*mut Object, Sel, *mut Object, *mut Object, *mut Object),
                ),
                method(
                    c"URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:",
                    redirect
                        as extern "C" fn(
                            *mut Object,
                            Sel,
                            *mut Object,
                            *mut Object,
                            *mut Object,
                            *mut Object,
                            Redirect,
                        ),
                ),
                method(c"desenHttpDeadline:", timed_out as extern "C" fn(*mut Object, Sel, *mut Object)),
                method(c"dealloc", dealloc as extern "C" fn(*mut Object, Sel)),
            ] {
                // SAFETY: every IMP matches the Foundation delegate declarations;
                // Disposition encodes the block argument as @?, not an object @.
                unsafe { class.add_method(&method)? };
            }
            let class = class.register();
            Ok((class, ivar_offset(class, STATE_IVAR)?))
        })
        .clone()
}

fn state(this: *mut Object) -> Option<Rc<State>> {
    let Some(Ok((_, offset))) = DELEGATE.get() else { return None };
    // SAFETY: callbacks receive a live delegate with this ivar; dealloc is
    // the only writer after creation. Clone before sending any other message.
    unsafe { this.cast::<u8>().offset(*offset).cast::<*const Rc<State>>().read().as_ref().cloned() }
}

/// The borrowed Foundation completion block. Apple's block ABI starts with
/// isa, flags, reserved and invoke; it remains live throughout this callback.
#[repr(C)]
struct Block {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: unsafe extern "C" fn(*mut Block, isize),
}

#[repr(transparent)]
#[derive(Clone, Copy)]
struct Disposition(*mut Block);
// SAFETY: a block argument is a pointer encoded as @? by Objective-C.
unsafe impl Encode for Disposition {
    const ENCODING: &'static str = "@?";
}

impl Disposition {
    fn call(self, allow: bool) {
        // SAFETY: Foundation supplied this live block with signature
        // void (^)(NSURLSessionResponseDisposition); invoke it exactly once.
        unsafe { ((*self.0).invoke)(self.0, if allow { 1 } else { 0 }) };
    }
}

#[repr(C)]
struct RedirectBlock {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: unsafe extern "C" fn(*mut RedirectBlock, *mut Object),
}

#[repr(transparent)]
#[derive(Clone, Copy)]
struct Redirect(*mut RedirectBlock);
// SAFETY: Objective-C declares this argument as a block pointer.
unsafe impl Encode for Redirect {
    const ENCODING: &'static str = "@?";
}

extern "C" fn redirect(
    this: *mut Object,
    _sel: Sel,
    _session: *mut Object,
    task: *mut Object,
    _response: *mut Object,
    request: *mut Object,
    completion: Redirect,
) {
    let allowed = state(this)
        .is_some_and(|state| state.entries.borrow().get(&task_id(task)).is_some_and(|e| e.redirects));
    // SAFETY: Foundation's live block takes the new NSURLRequest or nil;
    // it is invoked exactly once before this callback returns.
    unsafe {
        ((*completion.0).invoke)(completion.0, if allowed { request } else { nil() });
    }
}

extern "C" fn head(
    this: *mut Object,
    _sel: Sel,
    _session: *mut Object,
    task: *mut Object,
    response: *mut Object,
    disposition: Disposition,
) {
    let Some(state) = state(this) else {
        disposition.call(false);
        return;
    };
    // SAFETY: response is a live NSURLResponse. Non-HTTP responses are rejected.
    let is_http = bool_of(unsafe {
        send::<_, BOOL>(
            response,
            sel!(c"isKindOfClass:"),
            (ClassRef::get(c"NSHTTPURLResponse").map_or(nil(), ClassRef::as_object),),
        )
    });
    let id = task_id(task);
    let mut entries = state.entries.borrow_mut();
    let Some(entry) = entries.get_mut(&id) else {
        drop(entries);
        disposition.call(false);
        return;
    };
    if !is_http || entry.headed {
        drop(entries);
        state.finish(id, ResponsePart::Error { reason: NetworkFailure::Network });
        disposition.call(false);
        return;
    }
    entry.headed = true;
    let request = entry.request;
    let timer = entry.timer.take();
    drop(entries);
    if let Some(timer) = timer {
        timer.invalidate();
    }
    // SAFETY: NSHTTPURLResponse has NSInteger statusCode and NSDictionary headers.
    let status: isize = unsafe { send(response, sel!(c"statusCode"), ()) };
    let headers = headers(response);
    state.emit(request, ResponsePart::Head { status: status as u16, headers });
    // A receiver may have cancelled synchronously while processing the head.
    disposition.call(state.entries.borrow().contains_key(&id));
}

fn headers(response: *mut Object) -> Vec<Header> {
    // SAFETY: the response and its autoreleased dictionary/keys live in callback.
    let (dictionary, keys) = unsafe {
        let dictionary: *mut Object = send(response, sel!(c"allHeaderFields"), ());
        let keys: *mut Object = send(dictionary, sel!(c"allKeys"), ());
        (dictionary, Id::<NSArray>::retain(keys.cast()))
    };
    let Some(keys) = keys else { return Vec::new() };
    (0..keys.count())
        .filter_map(|i| {
            // SAFETY: i is a valid array index; dictionary values are header strings.
            unsafe {
                let key: *mut Object = send(keys.as_object(), sel!(c"objectAtIndex:"), (i,));
                let value: *mut Object = send(dictionary, sel!(c"objectForKey:"), (key,));
                Some(Header {
                    name: NSString::retained(key)?.to_string_lossy(),
                    value: NSString::retained(value)?.to_string_lossy(),
                })
            }
        })
        .collect()
}

extern "C" fn chunk(
    this: *mut Object,
    _sel: Sel,
    _session: *mut Object,
    task: *mut Object,
    data: *mut Object,
) {
    let Some(state) = state(this) else { return };
    let request = state.entries.borrow().get(&task_id(task)).filter(|e| e.headed).map(|e| e.request);
    let Some(request) = request else { return };
    // SAFETY: NSData's bytes remain valid for the callback. Empty NSData may
    // return NULL, so no slice is made for a zero length.
    let bytes = unsafe {
        let len: usize = send(data, sel!(c"length"), ());
        let ptr: *const c_void = send(data, sel!(c"bytes"), ());
        if len == 0 { Vec::new() } else { std::slice::from_raw_parts(ptr.cast::<u8>(), len).to_vec() }
    };
    state.emit(request, ResponsePart::Chunk { bytes });
}

extern "C" fn complete(
    this: *mut Object,
    _sel: Sel,
    _session: *mut Object,
    task: *mut Object,
    error: *mut Object,
) {
    let Some(state) = state(this) else { return };
    let id = task_id(task);
    let headed = state.entries.borrow().get(&id).is_some_and(|e| e.headed);
    state.finish(
        id,
        if error.is_null() && headed {
            ResponsePart::End
        } else {
            ResponsePart::Error { reason: NetworkFailure::Network }
        },
    );
}

extern "C" fn timed_out(this: *mut Object, _sel: Sel, timer: *mut Object) {
    let Some(state) = state(this) else { return };
    // SAFETY: the deadline timer's userInfo is the retained NSNumber task id.
    let id = unsafe {
        let info: *mut Object = send(timer, sel!(c"userInfo"), ());
        send::<_, usize>(info, sel!(c"unsignedIntegerValue"), ())
    };
    state.finish(id, ResponsePart::Error { reason: NetworkFailure::Timeout });
}

extern "C" fn dealloc(this: *mut Object, _sel: Sel) {
    if let Some(Ok((_, offset))) = DELEGATE.get() {
        // SAFETY: this is the last call to this delegate; take and clear its
        // exclusively owned Box. The Rc may outlive the delegate in a callback.
        unsafe {
            let slot = this.cast::<u8>().offset(*offset).cast::<*mut Rc<State>>();
            let ptr = slot.read();
            slot.write(std::ptr::null_mut());
            if !ptr.is_null() {
                drop(Box::from_raw(ptr));
            }
        }
    }
    if let Ok(class) = ClassRef::get(c"NSObject") {
        // SAFETY: NSObject is the direct superclass and dealloc takes no args.
        unsafe { send_super::<_, ()>(this, class, sel!(c"dealloc"), ()) };
    }
}
