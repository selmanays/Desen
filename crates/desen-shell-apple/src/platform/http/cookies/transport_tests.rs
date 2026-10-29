//! Two public send/take transport tests. NSURLSession owns the actual tasks,
//! delegates and completion blocks; a private NSURLProtocol supplies bytes.
//! No listener, DNS/TCP/TLS request, OS Keychain or default/global protocol
//! registration is used. This is a URL Loading System fixture, not real TCP.
use super::*;
use crate::platform::foundation::NSString;
use crate::platform::objc::{ClassBuilder, Method, Sel, bool_of, method, nil, send_super, to_bool};
use desen_frame::{HttpMethod, HttpRequest, NetworkFailure, Response, ResponsePart};
use std::ffi::{CStr, CString};
use std::sync::Condvar;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

type Obj = *mut Object;
type Client = super::super::HttpClient;
const CLASS: &CStr = c"DesenCookieTransportProtocol";
static PROTOCOL: OnceLock<Result<ClassRef, Error>> = OnceLock::new();
static NEXT: AtomicU64 = AtomicU64::new(1);
static ROUTES: OnceLock<Mutex<BTreeMap<String, Arc<Route>>>> = OnceLock::new();
static LOADS: OnceLock<Mutex<BTreeMap<usize, Arc<LoadState>>>> = OnceLock::new();
static OBSERVER: OnceLock<Result<ClassRef, Error>> = OnceLock::new();
static TRACES: OnceLock<Mutex<BTreeMap<usize, Arc<Trace>>>> = OnceLock::new();

struct Trace {
    original: Id<Object>,
    heads: AtomicUsize,
    redirects: AtomicUsize,
}
// SAFETY: the actual immutable Desen network delegate owns a synchronized
// Arc<Mutex<Replies>>, never UI. Observation uses only atomic counters.
unsafe impl Send for Trace {}
// SAFETY: the same delegate forwarding and atomic state are thread-safe.
unsafe impl Sync for Trace {}
fn trace(this: Obj) -> Option<Arc<Trace>> {
    TRACES.get()?.lock().ok()?.get(&(this as usize)).cloned()
}
extern "C" fn observed_head(
    this: Obj,
    cmd: Sel,
    session: Obj,
    task: Obj,
    response: Obj,
    completion: super::super::Completion,
) {
    if let Some(trace) = trace(this) {
        // SAFETY: exact SDK callback ABI, forwarded once to the existing real
        // delegate, not an acceptance helper or a simulated completion block.
        unsafe {
            send::<_, ()>(trace.original.as_object(), cmd, (session, task, response, completion));
        }
        trace.heads.fetch_add(1, Ordering::Release);
    }
}
extern "C" fn observed_redirect(
    this: Obj,
    cmd: Sel,
    session: Obj,
    task: Obj,
    response: Obj,
    request: Obj,
    completion: super::super::Completion,
) {
    if let Some(trace) = trace(this) {
        // SAFETY: exact SDK redirect callback ABI, including its real block.
        unsafe {
            send::<_, ()>(trace.original.as_object(), cmd, (session, task, response, request, completion));
        }
        trace.redirects.fetch_add(1, Ordering::Release);
    }
}
extern "C" fn responds(this: Obj, cmd: Sel, selector: Sel) -> ffi::BOOL {
    let own = ClassRef::get(c"NSObject").ok().is_some_and(|parent| {
        // SAFETY: call NSObject's normal selector-availability implementation.
        bool_of(unsafe { send_super::<_, ffi::BOOL>(this, parent, cmd, (selector,)) })
    });
    let forwarded = trace(this).is_some_and(|trace| {
        // SAFETY: the real delegate answers which callbacks it implements.
        bool_of(unsafe { send(trace.original.as_object(), cmd, (selector,)) })
    });
    to_bool(own || forwarded)
}
extern "C" fn forward(this: Obj, _: Sel, _: Sel) -> Obj {
    trace(this).map_or(nil(), |trace| trace.original.as_object())
}
extern "C" fn observer_dealloc(this: Obj, _: Sel) {
    if let Some(traces) = TRACES.get()
        && let Ok(mut traces) = traces.lock()
    {
        traces.remove(&(this as usize));
    }
    if let Ok(parent) = ClassRef::get(c"NSObject") {
        // SAFETY: continue the actual observer's one superclass destruction.
        unsafe {
            send_super::<_, ()>(this, parent, sel!(c"dealloc"), ());
        }
    }
}
fn observer(original: Obj) -> Result<(Id<Object>, Arc<Trace>), Error> {
    let class = OBSERVER
        .get_or_init(|| {
            let mut builder =
                ClassBuilder::new(c"DesenCookieTransportObserver", ClassRef::get(c"NSObject")?)?;
            builder.add_protocol(c"NSURLSessionDataDelegate")?;
            for entry in [
                method(
                    c"URLSession:dataTask:didReceiveResponse:completionHandler:",
                    observed_head as extern "C" fn(Obj, Sel, Obj, Obj, Obj, super::super::Completion),
                ),
                method(
                    c"URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:",
                    observed_redirect
                        as extern "C" fn(Obj, Sel, Obj, Obj, Obj, Obj, super::super::Completion),
                ),
                method(c"respondsToSelector:", responds as extern "C" fn(Obj, Sel, Sel) -> ffi::BOOL),
                method(c"forwardingTargetForSelector:", forward as extern "C" fn(Obj, Sel, Sel) -> Obj),
                method(c"dealloc", observer_dealloc as extern "C" fn(Obj, Sel)),
            ] {
                // SAFETY: all callbacks preserve their SDK and NSObject ABIs.
                unsafe {
                    builder.add_method(&entry)?;
                }
            }
            Ok(builder.register())
        })
        .clone()?;
    // SAFETY: keep the real network delegate and one owned observer alive.
    let original =
        unsafe { Id::<Object>::retain(original) }.ok_or(Error::Nil("fixture original delegate"))?;
    // SAFETY: new creates one initialized instance of our registered NSObject subclass.
    let raw: Obj = unsafe { send(class.as_object(), sel!(c"new"), ()) };
    // SAFETY: new returned nil or the observer's owned +1 reference.
    let object = unsafe { Id::<Object>::from_owned(raw) }.ok_or(Error::Nil("fixture observer"))?;
    let trace = Arc::new(Trace { original, heads: AtomicUsize::new(0), redirects: AtomicUsize::new(0) });
    TRACES
        .get_or_init(Mutex::default)
        .lock()
        .map_err(|_| Error::Unavailable("fixture observer state"))?
        .insert(object.as_object() as usize, trace.clone());
    Ok((object, trace))
}

#[derive(Default)]
struct StoreState {
    block: bool,
    fail: bool,
    entered: usize,
}
#[derive(Clone, Default)]
struct Memory {
    state: Arc<(Mutex<StoreState>, Condvar)>,
    bytes: Arc<Mutex<Option<Vec<u8>>>>,
}
impl Backend for Memory {
    fn load(&mut self, _: &str) -> Result<Option<Vec<u8>>, Error> {
        Ok(self.bytes.lock().unwrap().clone())
    }
    fn store(&mut self, _: &str, bytes: &[u8]) -> Result<(), Error> {
        let (lock, wake) = &*self.state;
        let mut state = lock.lock().unwrap();
        state.entered += 1;
        wake.notify_all();
        while state.block {
            state = wake.wait(state).unwrap();
        }
        if state.fail {
            return Err(Error::Unavailable("fixture persistent store failure"));
        }
        drop(state);
        *self.bytes.lock().unwrap() = Some(bytes.to_vec());
        Ok(())
    }
}
impl Memory {
    fn block(&self) -> usize {
        let mut s = self.state.0.lock().unwrap();
        s.block = true;
        s.entered
    }
    fn entered(&self, after: usize) -> bool {
        self.state.0.lock().unwrap().entered > after
    }
    fn release(&self, fail: bool) {
        let mut s = self.state.0.lock().unwrap();
        s.fail = fail;
        s.block = false;
        self.state.1.notify_all();
    }
}
#[derive(Clone)]
enum Action {
    Response,
    Redirect(String),
}
#[derive(Default)]
struct Events {
    starts: usize,
    stops: usize,
    response: usize,
    redirects: usize,
    body_attempted: usize,
    finished: usize,
    release_body: bool,
    release_finish: bool,
    cookies: Vec<Option<String>>,
}
struct Route {
    url: String,
    cookie: Option<String>,
    action: Action,
    events: Mutex<Events>,
    wake: Condvar,
}
#[derive(Default)]
struct LoadState {
    cancelled: AtomicBool,
    route: Mutex<Option<Arc<Route>>>,
}
fn load_state(this: Obj) -> Option<Arc<LoadState>> {
    let mut loads = LOADS.get_or_init(Mutex::default).lock().ok()?;
    Some(loads.entry(this as usize).or_default().clone())
}
fn text(object: Obj, selector: Sel) -> Option<String> {
    // SAFETY: caller uses only documented NSString-returning getters.
    unsafe { NSString::retained(send(object, selector, ())) }.map(|value| value.to_string_lossy())
}
extern "C" fn accepts(_: Obj, _: Sel, _: Obj) -> ffi::BOOL {
    to_bool(true)
}
extern "C" fn canonical(_: Obj, _: Sel, request: Obj) -> Obj {
    request
}
extern "C" fn equivalent(_: Obj, _: Sel, _: Obj, _: Obj) -> ffi::BOOL {
    to_bool(false)
}
fn protocol_class() -> Result<ClassRef, Error> {
    PROTOCOL
        .get_or_init(|| {
            let parent = ClassRef::get(c"NSURLProtocol")?;
            let mut builder = ClassBuilder::new(CLASS, parent)?;
            for entry in [
                method(c"startLoading", start as extern "C" fn(Obj, Sel)),
                method(c"stopLoading", stop as extern "C" fn(Obj, Sel)),
                method(c"dealloc", dealloc as extern "C" fn(Obj, Sel)),
            ] {
                // SAFETY: SDK NSURLProtocol's instance method signatures.
                unsafe {
                    builder.add_method(&entry)?;
                }
            }
            let class = builder.register();
            // SAFETY: public Objective-C runtime lookup of this actual registered
            // class's metaclass. No ISA layout assumptions or private API.
            let meta = unsafe { ffi::objc_getMetaClass(CLASS.as_ptr()) };
            if meta.is_null() {
                return Err(Error::Nil("fixture protocol metaclass"));
            }
            for entry in [
                method(c"canInitWithRequest:", accepts as extern "C" fn(Obj, Sel, Obj) -> ffi::BOOL),
                method(c"canInitWithTask:", accepts as extern "C" fn(Obj, Sel, Obj) -> ffi::BOOL),
                method(c"canonicalRequestForRequest:", canonical as extern "C" fn(Obj, Sel, Obj) -> Obj),
                method(
                    c"requestIsCacheEquivalent:toRequest:",
                    equivalent as extern "C" fn(Obj, Sel, Obj, Obj) -> ffi::BOOL,
                ),
            ] {
                add_class_method(meta, &entry)?;
            }
            Ok(class)
        })
        .clone()
}
fn add_class_method(meta: *mut ffi::Class, entry: &Method) -> Result<(), Error> {
    let types = CString::new(entry.types.as_str()).map_err(|_| Error::Encoding)?;
    // SAFETY: typed method() builds the exact SDK class-method ABI; meta is
    // this private fixture class's real metaclass and runtime copies types.
    if bool_of(unsafe {
        ffi::class_addMethod(meta, ffi::sel_registerName(entry.sel.as_ptr()), entry.imp, types.as_ptr())
    }) {
        Ok(())
    } else {
        Err(Error::AddMethod(entry.sel))
    }
}
extern "C" fn start(this: Obj, _: Sel) {
    autoreleasepool(|| {
        if begin(this).is_err() {
            fail(this);
        }
    });
}
extern "C" fn stop(this: Obj, _: Sel) {
    let state = LOADS
        .get()
        .and_then(|loads| loads.lock().ok().and_then(|loads| loads.get(&(this as usize)).cloned()));
    if let Some(state) = state {
        state.cancelled.store(true, Ordering::Release);
        if let Ok(route) = state.route.lock()
            && let Some(route) = route.as_ref()
        {
            if let Ok(mut e) = route.events.lock() {
                e.stops += 1;
            }
            route.wake.notify_all();
        }
    }
}
extern "C" fn dealloc(this: Obj, _: Sel) {
    if let Some(loads) = LOADS.get()
        && let Ok(mut loads) = loads.lock()
    {
        loads.remove(&(this as usize));
    }
    if let Ok(parent) = ClassRef::get(c"NSURLProtocol") {
        // SAFETY: continue this real instance's destruction in its superclass.
        unsafe {
            send_super::<_, ()>(this, parent, sel!(c"dealloc"), ());
        }
    }
}
struct Loading {
    protocol: Id<Object>,
    client: Id<Object>,
    state: Arc<LoadState>,
    route: Arc<Route>,
}
// SAFETY: these are actual URL Loading System network objects, never UI.
// NSURLProtocolClient is SDK-declared NS_SWIFT_SENDABLE; retained objects
// remain live through one producer thread and stop uses only atomics/mutexes.
unsafe impl Send for Loading {}
fn begin(this: Obj) -> Result<(), Error> {
    let state = load_state(this).ok_or(Error::Unavailable("fixture load state"))?;
    // SAFETY: inherited NSURLProtocol getters own actual loading-system input.
    let (request, client): (Obj, Obj) =
        unsafe { (send(this, sel!(c"request"), ()), send(this, sel!(c"client"), ())) };
    // SAFETY: request is the live inherited NSURLRequest; URL is its borrowed getter.
    let url: Obj = unsafe { send(request, sel!(c"URL"), ()) };
    let url = text(url, sel!(c"absoluteString")).ok_or(Error::Nil("fixture request URL"))?;
    let route = ROUTES
        .get_or_init(Mutex::default)
        .lock()
        .map_err(|_| Error::Unavailable("fixture routes"))?
        .get(&url)
        .cloned()
        .ok_or(Error::Unavailable("unknown fixture route"))?;
    let key = NSString::new("Cookie")?;
    // SAFETY: the actual native request's copied private Cookie field only;
    // these sessions use solely fixture values, never account credentials.
    let cookie =
        unsafe { NSString::retained(send(request, sel!(c"valueForHTTPHeaderField:"), (key.as_object(),))) }
            .map(|value| value.to_string_lossy());
    {
        let mut e = route.events.lock().map_err(|_| Error::Unavailable("fixture events"))?;
        e.starts += 1;
        e.cookies.push(cookie);
    }
    *state.route.lock().map_err(|_| Error::Unavailable("fixture route owner"))? = Some(route.clone());
    route.wake.notify_all();
    if state.cancelled.load(Ordering::Acquire) {
        return Ok(());
    }
    // SAFETY: getters supplied live +0 objects; retain through async delivery.
    let protocol = unsafe { Id::<Object>::retain(this) }.ok_or(Error::Nil("fixture protocol"))?;
    // SAFETY: NSURLProtocol supplied its live client; retain owns it through delivery.
    let client = unsafe { Id::<Object>::retain(client) }.ok_or(Error::Nil("fixture protocol client"))?;
    let load = Loading { protocol, client, state, route };
    std::thread::Builder::new()
        .name("desen-cookie-protocol".into())
        .spawn(move || produce(load))
        .map_err(|_| Error::Unavailable("fixture protocol producer"))?;
    Ok(())
}
fn fail(this: Obj) {
    autoreleasepool(|| {
        let Ok(class) = ClassRef::get(c"NSError") else { return };
        let Ok(domain) = NSString::new("NSURLErrorDomain") else { return };
        // SAFETY: standard NSError/NSURLProtocolClient public API. Unknown
        // routes fail inside this fixture instead of falling back to sockets.
        unsafe {
            let client: Obj = send(this, sel!(c"client"), ());
            let error: Obj = send(
                class.as_object(),
                sel!(c"errorWithDomain:code:userInfo:"),
                (domain.as_object(), -1002isize, nil()),
            );
            send::<_, ()>(client, sel!(c"URLProtocol:didFailWithError:"), (this, error));
        }
    });
}
fn response(route: &Route, status: isize) -> Result<Id<Object>, Error> {
    let class = ClassRef::get(c"NSMutableDictionary")?;
    // SAFETY: dictionary is a real autoreleased NSMutableDictionary.
    let fields: Obj = unsafe { send(class.as_object(), sel!(c"dictionary"), ()) };
    for (key, value) in [
        ("Content-Type", Some("application/json".to_string())),
        ("X-Request-Id", Some("fixture-visible".to_string())),
        ("Set-Cookie", route.cookie.clone()),
        (
            "sEt-CoOkIe2",
            route
                .cookie
                .as_ref()
                .map(|_| "obsolete_fixture=host-only; Version=1; Max-Age=600; Path=/".to_string()),
        ),
    ] {
        if let Some(value) = value {
            let key = NSString::new(key)?;
            let value = NSString::new(&value)?;
            // SAFETY: the dictionary retains the live fixture strings.
            unsafe {
                send::<_, ()>(fields, sel!(c"setObject:forKey:"), (value.as_object(), key.as_object()));
            }
        }
    }
    let url = super::super::checked_url(&route.url)?;
    let version = NSString::new("HTTP/1.1")?;
    let class = ClassRef::get(c"NSHTTPURLResponse")?;
    // SAFETY: documented Foundation HTTP response initializer.
    let raw: Obj = unsafe {
        let allocated: Obj = send(class.as_object(), sel!(c"alloc"), ());
        send(
            allocated,
            sel!(c"initWithURL:statusCode:HTTPVersion:headerFields:"),
            (url.as_object(), status, version.as_object(), fields),
        )
    };
    // SAFETY: init returned nil or the HTTP response's owned +1 reference.
    unsafe { Id::<Object>::from_owned(raw) }.ok_or(Error::Nil("fixture HTTP response"))
}
fn produce(load: Loading) {
    autoreleasepool(|| {
        if produce_inner(&load).is_err() && !load.state.cancelled.load(Ordering::Acquire) {
            fail(load.protocol.as_object());
        }
    });
}
fn produce_inner(load: &Loading) -> Result<(), Error> {
    let object = load.protocol.as_object();
    let client = load.client.as_object();
    if load.state.cancelled.load(Ordering::Acquire) {
        return Ok(());
    }
    match &load.route.action {
        Action::Redirect(target) => {
            let url = super::super::checked_url(target)?;
            let class = ClassRef::get(c"NSURLRequest")?;
            // SAFETY: real proposed redirect request, supplied to the actual
            // loading-system client rather than calling Desen's delegate.
            let request: Obj =
                unsafe { send(class.as_object(), sel!(c"requestWithURL:"), (url.as_object(),)) };
            let response = response(&load.route, 302)?;
            // SAFETY: all objects are retained URL Loading System inputs and
            // the selector has the documented three-object callback ABI.
            unsafe {
                send::<_, ()>(
                    client,
                    sel!(c"URLProtocol:wasRedirectedToRequest:redirectResponse:"),
                    (object, request, response.as_object()),
                );
            }
            load.route.events.lock().map_err(|_| Error::Unavailable("fixture redirect"))?.redirects += 1;
            load.route.wake.notify_all();
            // Redirect ownership returns to NSURLSession; do not invent a
            // terminal success or also deliver a response/body for this load.
        }
        Action::Response => {
            let response = response(&load.route, 200)?;
            // SAFETY: public NSURLProtocolClient ingress. 2 is the SDK's
            // NSURLCacheStorageNotAllowed, preserving this session's no-cache.
            unsafe {
                send::<_, ()>(
                    client,
                    sel!(c"URLProtocol:didReceiveResponse:cacheStoragePolicy:"),
                    (object, response.as_object(), 2usize),
                );
            }
            load.route.events.lock().map_err(|_| Error::Unavailable("fixture response"))?.response += 1;
            load.route.wake.notify_all();
            if !wait(load, |e| e.release_body)? {
                return Ok(());
            }
            let class = ClassRef::get(c"NSData")?;
            let body = b"{\"fixture\":true}";
            // SAFETY: NSData copies these initialized fixture bytes, then the
            // real loading system receives that data (not Desen's chunk fn).
            load.route.events.lock().map_err(|_| Error::Unavailable("fixture body"))?.body_attempted += 1;
            load.route.wake.notify_all();
            // Attempt is recorded before this public client call, which may
            // block until response disposition. Positive body evidence is
            // the actual bytes observed through HttpClient.take below.
            // SAFETY: NSData copies initialized bytes; protocol and client
            // remain retained while the loading system consumes that data.
            unsafe {
                let data: Obj = send(
                    class.as_object(),
                    sel!(c"dataWithBytes:length:"),
                    (body.as_ptr().cast::<c_void>(), body.len()),
                );
                send::<_, ()>(client, sel!(c"URLProtocol:didLoadData:"), (object, data));
            }
            if !wait(load, |e| e.release_finish)? {
                return Ok(());
            }
            // SAFETY: this retained client receives its protocol's single finish callback.
            unsafe {
                send::<_, ()>(client, sel!(c"URLProtocolDidFinishLoading:"), (object,));
            }
            load.route.events.lock().map_err(|_| Error::Unavailable("fixture finish"))?.finished += 1;
            load.route.wake.notify_all();
        }
    }
    Ok(())
}
fn wait(load: &Loading, ready: impl Fn(&Events) -> bool) -> Result<bool, Error> {
    let events = load.route.events.lock().map_err(|_| Error::Unavailable("fixture wait"))?;
    let (_events, timed) = load
        .route
        .wake
        .wait_timeout_while(events, Duration::from_secs(10), |events| {
            !ready(events) && !load.state.cancelled.load(Ordering::Acquire)
        })
        .map_err(|_| Error::Unavailable("fixture wait"))?;
    if timed.timed_out() {
        return Err(Error::Unavailable("fixture producer control timed out"));
    }
    Ok(!load.state.cancelled.load(Ordering::Acquire))
}

struct Scenario {
    client: Client,
    jar: Arc<Jar>,
    memory: Memory,
    routes: Vec<Arc<Route>>,
    trace: Arc<Trace>,
}
impl Scenario {
    fn new(redirect: bool) -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let prefix = format!("https://cookie-transport.invalid/{id}");
        let seed = format!("{prefix}/seed");
        let next = format!("{prefix}/next");
        let route = Arc::new(Route {
            url: seed.clone(),
            cookie: Some("transport_fixture=private; Max-Age=600; Path=/; Secure; HttpOnly".into()),
            action: if redirect { Action::Redirect(next.clone()) } else { Action::Response },
            events: Mutex::default(),
            wake: Condvar::new(),
        });
        let target = Arc::new(Route {
            url: next,
            cookie: None,
            action: Action::Response,
            events: Mutex::default(),
            wake: Condvar::new(),
        });
        for route in [&route, &target] {
            ROUTES.get_or_init(Mutex::default).lock().unwrap().insert(route.url.clone(), route.clone());
        }
        let memory = Memory::default();
        let root = std::env::temp_dir().join(format!("desen-cookie-transport-{}-{id}", std::process::id()));
        let jar = Jar::with_backend(&root, Box::new(memory.clone())).unwrap();
        jar.fixture_barrier().unwrap();
        let mut client = Client::default();
        client.owner = Some(super::super::super::credentials::Namespace::for_data_root(&root).unwrap());
        client.shared.lock().unwrap().cookie_jar = Some(jar.clone());
        client.ensure_session().unwrap();
        let trace = install_private_protocol(&mut client).unwrap();
        Self { client, jar, memory, routes: vec![route, target], trace }
    }
    fn send(&mut self, index: usize, id: u64) {
        self.client
            .send(HttpRequest {
                id,
                method: HttpMethod::Get,
                url: self.routes[index].url.clone(),
                headers: Vec::new(),
                body: None,
                credentials: Vec::new(),
                cookies: true,
                timeout: 8000,
                stream: None,
            })
            .unwrap();
    }
    fn release(&self, body: bool, finish: bool) {
        for route in &self.routes {
            let mut e = route.events.lock().unwrap();
            e.release_body = body;
            e.release_finish = finish;
            route.wake.notify_all();
        }
    }
    fn collect_until(&mut self, ready: impl Fn(&Self, &[Response]) -> bool) -> Vec<Response> {
        let end = Instant::now() + Duration::from_secs(8);
        let mut replies = Vec::new();
        loop {
            replies.extend(self.client.take());
            if ready(self, &replies) {
                return replies;
            }
            assert!(
                Instant::now() < end,
                "actual NSURLSession fixture delivery did not reach its asserted phase"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}
impl Drop for Scenario {
    fn drop(&mut self) {
        self.memory.release(false);
        self.release(true, true);
        drop(self.client.close());
        if let Some(routes) = ROUTES.get()
            && let Ok(mut routes) = routes.lock()
        {
            for route in &self.routes {
                routes.remove(&route.url);
            }
        }
    }
}
fn install_private_protocol(client: &mut Client) -> Result<Arc<Trace>, Error> {
    let protocol = protocol_class()?;
    let class = ClassRef::get(c"NSArray")?;
    let old = client.session.take().ok_or(Error::Nil("fixture existing session"))?;
    // SAFETY: configuration is the actual production session's copied config;
    // the ONLY changed setting is this fixture's private protocolClasses.
    let configuration: Obj = unsafe { send(old.as_object(), sel!(c"configuration"), ()) };
    // SAFETY: configuration is the copied mutable Foundation configuration;
    // the array retains our registered protocol class for this session only.
    unsafe {
        let classes: Obj = send(class.as_object(), sel!(c"arrayWithObject:"), (protocol.as_object(),));
        send::<_, ()>(configuration, sel!(c"setProtocolClasses:"), (classes,));
    }
    let (observer, trace) =
        observer(client.delegate.as_ref().ok_or(Error::Nil("fixture delegate"))?.as_object())?;
    let class = ClassRef::get(c"NSURLSession")?;
    // SAFETY: the transparent observer forwards every supported real callback
    // to that exact original delegate; it does not synthesize any callbacks.
    let raw: Obj = unsafe {
        send(
            class.as_object(),
            sel!(c"sessionWithConfiguration:delegate:delegateQueue:"),
            (configuration, observer.as_object(), nil()),
        )
    };
    // SAFETY: the session factory returns a live NSURLSession; retain owns it.
    client.session = Some(unsafe { Id::retain(raw.cast()) }.ok_or(Error::Nil("fixture custom session"))?);
    // SAFETY: verify the actual new session configuration before any public
    // send can create a task. No global registerClass or implicit fallback.
    let installed: Obj = unsafe {
        let config: Obj = send(
            client.session.as_ref().ok_or(Error::Nil("fixture session"))?.as_object(),
            sel!(c"configuration"),
            (),
        );
        send(config, sel!(c"protocolClasses"), ())
    };
    // SAFETY: protocolClasses returned this live NSArray of registered classes.
    let count: usize = unsafe { send(installed, sel!(c"count"), ()) };
    if count != 1 {
        return Err(Error::Unavailable("fixture private protocol configuration"));
    }
    // SAFETY: count was checked as one, so index zero is in the retained array.
    let first: Obj = unsafe { send(installed, sel!(c"objectAtIndex:"), (0usize,)) };
    if first != protocol.as_object() {
        return Err(Error::Unavailable("fixture private protocol identity"));
    }
    // SAFETY: this unused old session has no task; the new session and Client
    // retain the same actual delegate/reply state. No closed flag is forged.
    unsafe {
        send::<_, ()>(old.as_object(), sel!(c"invalidateAndCancel"), ());
    }
    Ok(trace)
}
fn assert_private_headers(replies: &[Response]) {
    for response in replies {
        if let ResponsePart::Head { headers, .. } = &response.part {
            assert!(
                headers
                    .iter()
                    .any(|h| h.name.eq_ignore_ascii_case("x-request-id") && h.value == "fixture-visible")
            );
            assert!(
                !headers.iter().any(|h| h.name.eq_ignore_ascii_case("set-cookie")
                    || h.name.eq_ignore_ascii_case("set-cookie2")),
                "actual NSURLSession cookie response headers must stay host-only"
            );
        }
    }
}
#[test]
fn real_session_cookie_headers_stay_private_and_next_request_uses_the_owner_jar() {
    autoreleasepool(|| {
        let mut s = Scenario::new(false);
        s.release(true, true);
        s.send(0, 4401);
        let replies = s.collect_until(|_, r| {
            r.iter().any(|x| matches!(x.part, ResponsePart::End | ResponsePart::Error { .. }))
        });
        assert_eq!(
            s.routes[0].events.lock().unwrap().starts,
            1,
            "fixture setup: actual private NSURLProtocol must handle the load"
        );
        assert!(
            replies.iter().any(|r| matches!(r.part, ResponsePart::Head { status: 200, .. })),
            "fixture or current-product failure before real HTTP Head; this is not the privacy regression oracle"
        );
        assert_private_headers(&replies);
        assert!(!replies.iter().any(|r| matches!(r.part, ResponsePart::Error { .. })));
        assert_eq!(s.routes[0].events.lock().unwrap().cookies.as_slice(), [None]);
        s.send(1, 4402);
        let next = s.collect_until(|_, r| {
            r.iter().any(|x| {
                x.request == 4402 && matches!(x.part, ResponsePart::End | ResponsePart::Error { .. })
            })
        });
        assert_private_headers(&next);
        assert!(!next.iter().any(|r| matches!(r.part, ResponsePart::Error { .. })));
        assert!(
            s.routes[1].events.lock().unwrap().cookies.iter().any(|cookie| cookie
                .as_ref()
                .is_some_and(|cookie| cookie.contains("transport_fixture=private"))),
            "the real next NSURLSession request must contain the private jar cookie"
        );
    });
}
#[test]
fn real_session_head_body_and_redirect_wait_for_store_ack_and_fail_closed() {
    autoreleasepool(|| {
        for redirect in [false, true] {
            for fail_store in [false, true] {
                let mut s = Scenario::new(redirect);
                let entered = s.memory.block();
                s.release(true, false);
                s.send(0, 4403);
                // A functional pre-ack03 BASE can expose actual Head/Chunk before
                // ever calling store. Observe either route, then assert the real
                // semantic boundary; a missing new API or timeout is not RED.
                let early = s.collect_until(|s, r| {
                    (if redirect {
                        s.trace.redirects.load(Ordering::Acquire) > 0
                    } else {
                        s.trace.heads.load(Ordering::Acquire) > 0
                    }) || r.iter().any(|x| matches!(x.part, ResponsePart::Error { .. }))
                });
                assert!(
                    if redirect {
                        s.trace.redirects.load(Ordering::Acquire) > 0
                    } else {
                        s.trace.heads.load(Ordering::Acquire) > 0
                    },
                    "actual NSURLSession callback was not forwarded/returned: fixture/platform compatibility failure, not semantic RED"
                );
                assert!(
                    !early.iter().any(|r| matches!(r.part, ResponsePart::Error { .. })),
                    "fixture/platform or unrelated product error before the acceptance assertion; not semantic RED for this proof"
                );
                assert!(
                    early.is_empty(),
                    "actual header/body/terminal acceptance escaped before persistent store ack"
                );
                let preparing = s.collect_until(|s, r| s.memory.entered(entered) || !r.is_empty());
                assert!(preparing.is_empty(), "actual response escaped while persistence worker was pending");
                assert!(
                    s.memory.entered(entered),
                    "actual response cookie persistence must enter the controlled worker"
                );
                if redirect {
                    assert_eq!(
                        s.routes[1].events.lock().unwrap().starts,
                        0,
                        "real redirect follow-up cannot start before persistence"
                    );
                } else {
                    let body = s.collect_until(|s, r| {
                        s.routes[0].events.lock().unwrap().body_attempted > 0 || !r.is_empty()
                    });
                    assert!(body.is_empty(), "real body became visible before ack");
                }
                s.memory.release(fail_store);
                let barrier = s.jar.fixture_barrier();
                assert_eq!(barrier.is_err(), fail_store);
                if fail_store {
                    let replies = s
                        .collect_until(|_, r| r.iter().any(|x| matches!(x.part, ResponsePart::Error { .. })));
                    assert!(matches!(
                        replies.as_slice(),
                        [Response {
                            request: 4403,
                            part: ResponsePart::Error { reason: NetworkFailure::Network }
                        }]
                    ));
                    if redirect {
                        assert_eq!(s.routes[1].events.lock().unwrap().starts, 0);
                    }
                    // A redirect's source protocol may already have stopped as
                    // part of redirect handoff. Head failure instead keeps its
                    // source load open, so stopLoading proves actual cancellation.
                    if !redirect {
                        let late = s.collect_until(|s, r| {
                            s.routes[0].events.lock().unwrap().stops > 0 || !r.is_empty()
                        });
                        assert!(late.is_empty(), "late response after failed store");
                    }
                } else {
                    s.release(true, true);
                    let replies = s.collect_until(|_, r| {
                        r.iter().any(|x| matches!(x.part, ResponsePart::End | ResponsePart::Error { .. }))
                    });
                    assert_private_headers(&replies);
                    assert!(replies.iter().any(|r| matches!(r.part, ResponsePart::Head { status: 200, .. })));
                    let bytes = replies
                        .iter()
                        .filter_map(|r| {
                            if let ResponsePart::Chunk { bytes } = &r.part {
                                Some(bytes.as_slice())
                            } else {
                                None
                            }
                        })
                        .flatten()
                        .copied()
                        .collect::<Vec<_>>();
                    assert_eq!(bytes, b"{\"fixture\":true}");
                    assert!(!replies.iter().any(|r| matches!(r.part, ResponsePart::Error { .. })));
                    if redirect {
                        assert_eq!(s.routes[0].events.lock().unwrap().redirects, 1);
                        assert_eq!(s.routes[1].events.lock().unwrap().starts, 1);
                    }
                }
            }
        }
    });
}
