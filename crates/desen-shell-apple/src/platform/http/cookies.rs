//! One process-session jar per actual app owner; persistent cookies stay in
//! that owner's Keychain namespace, never in core or a shared browser store.
use super::super::ffi::{self, Object};
use super::super::objc::{ClassRef, Error, Id, Message, autoreleasepool, sel, send};
use desen_core::base::sha256::{sha256, to_hex};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak, mpsc};

const LOADING: u8 = 0;
const READY: u8 = 1;
const FAILED: u8 = 2;
const OWNER_CLOSED: u8 = 3;

pub(super) trait Backend: Send + 'static {
    fn load(&mut self, service: &str) -> Result<Option<Vec<u8>>, Error>;
    fn store(&mut self, service: &str, bytes: &[u8]) -> Result<(), Error>;
}
struct Keychain;
impl Backend for Keychain {
    fn load(&mut self, service: &str) -> Result<Option<Vec<u8>>, Error> {
        super::super::credentials::keychain_load_bytes(service, "cookies.v1")
            .map_err(|_| Error::Unavailable("native cookie storage"))
    }
    fn store(&mut self, service: &str, bytes: &[u8]) -> Result<(), Error> {
        // An encoded empty array overwrites a previously populated record;
        // deleting a cookie must not resurrect an old durable image.
        super::super::credentials::keychain_store_bytes(service, "cookies.v1", bytes)
            .map_err(|_| Error::Unavailable("native cookie storage"))
    }
}
/// Host-only result of a real persistent write; no cookie data is exposed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CookieFailure {
    Storage,
    OwnerClosed,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReceiptStatus {
    Pending,
    Durable,
    Failed(CookieFailure),
}
#[derive(Clone)]
pub(super) struct Receipt(Arc<AtomicU8>);
impl Receipt {
    pub(super) fn status(&self) -> ReceiptStatus {
        match self.0.load(Ordering::Acquire) {
            READY => ReceiptStatus::Durable,
            FAILED => ReceiptStatus::Failed(CookieFailure::Storage),
            OWNER_CLOSED => ReceiptStatus::Failed(CookieFailure::OwnerClosed),
            _ => ReceiptStatus::Pending,
        }
    }
}
struct State {
    status: AtomicU8,
    closed: AtomicBool,
    wake: mpsc::SyncSender<Job>,
    receipts: Mutex<Vec<Weak<AtomicU8>>>,
    access: Mutex<()>,
    mutation: AtomicU64,
    durable: AtomicU64,
    exhausted: AtomicBool,
}
enum Job {
    Changed,
    #[cfg(test)]
    Barrier(mpsc::Sender<Result<(), Error>>),
}
impl State {
    fn wake(&self) {
        // One current snapshot plus one pending wake, never one retained
        // cookie image or thread per Set-Cookie callback.
        let _ = self.wake.try_send(Job::Changed);
    }
}

pub(super) struct Jar {
    storage: Id<Object>,
    state: Arc<State>,
}
// SAFETY: the wrapper only forwards to Foundation's synchronized,
// sendable NSHTTPCookieStorage. Its Rust callback touches atomics/channel.
unsafe impl Send for Jar {}
// SAFETY: neither Jar nor the wrapper exposes a mutable Rust reference.
unsafe impl Sync for Jar {}

// Session-only cookies belong to the app's process session, not to the
// lifetime of an individual HTTP client or NSURLSession. A strong owner
// intentionally survives a zero-client gap and dies with this process.
static JARS: OnceLock<Mutex<BTreeMap<PathBuf, Arc<Jar>>>> = OnceLock::new();
impl Jar {
    pub(super) fn for_root(root: &Path) -> Result<Arc<Self>, Error> {
        Self::for_root_using(root, Box::new(Keychain))
    }
    fn for_root_using(root: &Path, backend: Box<dyn Backend>) -> Result<Arc<Self>, Error> {
        let root = std::path::absolute(root).map_err(|_| Error::Unavailable("native cookie owner"))?;
        let mut entries = JARS
            .get_or_init(Mutex::default)
            .lock()
            .map_err(|_| Error::Unavailable("native cookie registry"))?;
        if let Some(existing) = entries.get(&root) {
            return Ok(existing.clone());
        }
        // Creation does no Keychain I/O or callbacks into this registry.
        // Publishing only one owner avoids competing cold-load/write workers.
        let jar = Self::with_backend(&root, backend)?;
        entries.insert(root, jar.clone());
        Ok(jar)
    }
    #[cfg(test)]
    pub(super) fn fixture_owner(root: &Path, backend: Box<dyn Backend>) -> Result<Arc<Self>, Error> {
        Self::for_root_using(root, backend)
    }
    #[cfg(test)]
    pub(super) fn fixture_barrier(&self) -> Result<(), Error> {
        let (reply, receive) = mpsc::channel();
        self.state.wake.send(Job::Barrier(reply)).map_err(|_| Error::Unavailable("native cookie worker"))?;
        receive.recv().map_err(|_| Error::Unavailable("native cookie worker"))?
    }
    pub(super) fn with_backend(root: &Path, backend: Box<dyn Backend>) -> Result<Arc<Self>, Error> {
        let root = std::path::absolute(root).map_err(|_| Error::Unavailable("native cookie owner"))?;
        let service = format!("desen.cookies.{}", to_hex(&sha256(root.as_os_str().as_encoded_bytes())));
        let (wake, receive) = mpsc::sync_channel(1);
        let state = Arc::new(State {
            status: AtomicU8::new(LOADING),
            closed: AtomicBool::new(false),
            wake,
            receipts: Mutex::new(Vec::new()),
            access: Mutex::new(()),
            mutation: AtomicU64::new(0),
            durable: AtomicU64::new(0),
            exhausted: AtomicBool::new(false),
        });
        let class = ClassRef::get(c"NSURLSessionConfiguration")?;
        // SAFETY: Foundation supplies a private ephemeral jar; neither this
        // path nor the bridge ever asks for sharedHTTPCookieStorage.
        let backing = unsafe {
            let config =
                send::<_, *mut Object>(class.as_object(), sel!(c"ephemeralSessionConfiguration"), ());
            send::<_, *mut Object>(config, sel!(c"HTTPCookieStorage"), ())
        };
        if backing.is_null() {
            return Err(Error::Nil("private cookie storage"));
        }
        let context = Box::into_raw(Box::new(state.clone())).cast::<c_void>();
        // SAFETY: the bridge retains backing, owns context on success and
        // calls only these non-unwinding, context-matched Rust callbacks.
        let raw = unsafe { ffi::desen_cookie_storage_new(backing, context, changed, release) };
        // SAFETY: bridge returns nil or an owned +1 wrapper.
        let Some(storage) = (unsafe { Id::<Object>::from_owned(raw) }) else {
            // SAFETY: nil means the bridge did not take context ownership.
            unsafe {
                release(context);
            }
            return Err(Error::Nil("private cookie wrapper"));
        };
        let worker_storage = ThreadStorage(storage.clone());
        let worker_state = state.clone();
        std::thread::Builder::new()
            .name("desen-cookies".into())
            .spawn(move || work(worker_storage, worker_state, receive, service, backend))
            .map_err(|_| Error::Unavailable("native cookie worker"))?;
        Ok(Arc::new(Self { storage, state }))
    }
    /// Call after the host has applied this actual response's cookies to
    /// the private Foundation jar. Registration precedes the worker wake;
    /// a receipt cannot miss a fast snapshot/store completion.
    pub(super) fn checkpoint(&self) -> Result<Receipt, Error> {
        if self.state.closed.load(Ordering::Acquire) {
            return Err(Error::Closed("native cookie owner"));
        }
        let receipt = Receipt(Arc::new(AtomicU8::new(LOADING)));
        self.state
            .receipts
            .lock()
            .map_err(|_| Error::Unavailable("native cookie receipts"))?
            .push(Arc::downgrade(&receipt.0));
        self.state.wake();
        Ok(receipt)
    }
    /// Explicit host ingress/egress: NSURLSession automatic handling stays
    /// disabled, so a hidden later mutation cannot bypass this receipt.
    pub(super) fn apply_request(&self, request: *mut Object) -> Result<bool, Error> {
        let _access = self.state.access.lock().map_err(|_| Error::Unavailable("native cookie access"))?;
        if !self.ready()? {
            return Ok(false);
        }
        // SAFETY: caller owns a live mutable Foundation network request.
        let url: *mut Object = unsafe { send(request, sel!(c"URL"), ()) };
        let url = cookie_url(url)?;
        let cookie = super::super::foundation::NSString::new("Cookie")?;
        let cookie2 = super::super::foundation::NSString::new("Cookie2")?;
        // SAFETY: setters copy object arguments, and nil clears old headers.
        unsafe {
            send::<_, ()>(request, sel!(c"setHTTPShouldHandleCookies:"), (ffi::NO,));
            send::<_, ()>(
                request,
                sel!(c"setValue:forHTTPHeaderField:"),
                (std::ptr::null_mut::<Object>(), cookie.as_object()),
            );
            send::<_, ()>(
                request,
                sel!(c"setValue:forHTTPHeaderField:"),
                (std::ptr::null_mut::<Object>(), cookie2.as_object()),
            );
        }
        let class = ClassRef::get(c"NSHTTPCookie")?;
        // SAFETY: Foundation owns URL/domain/path/Secure matching and header
        // generation. These fields never enter frame/core header values.
        let cookies: *mut Object =
            unsafe { send(self.object(), sel!(c"cookiesForURL:"), (url.as_object(),)) };
        if cookies.is_null() {
            return Ok(true);
        }
        // SAFETY: cookies is the live non-nil NSArray returned by Foundation.
        let fields: *mut Object =
            unsafe { send(class.as_object(), sel!(c"requestHeaderFieldsWithCookies:"), (cookies,)) };
        if fields.is_null() {
            return Err(Error::Nil("native cookie request headers"));
        }
        // SAFETY: the real Foundation dictionary contains NSString keys/values.
        unsafe {
            let keys: *mut Object = send(fields, sel!(c"allKeys"), ());
            let count: usize = send(keys, sel!(c"count"), ());
            for index in 0..count {
                let key: *mut Object = send(keys, sel!(c"objectAtIndex:"), (index,));
                let value: *mut Object = send(fields, sel!(c"objectForKey:"), (key,));
                send::<_, ()>(request, sel!(c"setValue:forHTTPHeaderField:"), (value, key));
            }
        }
        Ok(true)
    }
    pub(super) fn accept_response(&self, response: *mut Object) -> Result<Receipt, Error> {
        let _access = self.state.access.lock().map_err(|_| Error::Unavailable("native cookie access"))?;
        // Keep the existing native response type/header-byte guard; filtering
        // the frame copy does not alter Foundation's original host response.
        super::response_head(response, false).ok_or(Error::Unavailable("native cookie response"))?;
        let class = ClassRef::get(c"NSHTTPCookie")?;
        // SAFETY: response_head verified the actual NSHTTPURLResponse type.
        let (fields, url): (*mut Object, *mut Object) =
            unsafe { (send(response, sel!(c"allHeaderFields"), ()), send(response, sel!(c"URL"), ())) };
        let url = cookie_url(url)?;
        // SAFETY: official Foundation cookie parsing and acceptance policy,
        // applied only to this owner's real private cookie storage.
        unsafe {
            let cookies: *mut Object = send(
                class.as_object(),
                sel!(c"cookiesWithResponseHeaderFields:forURL:"),
                (fields, url.as_object()),
            );
            let count: usize = if cookies.is_null() { 0 } else { send(cookies, sel!(c"count"), ()) };
            if count != 0 {
                send::<_, ()>(
                    self.object(),
                    sel!(c"setCookies:forURL:mainDocumentURL:"),
                    (cookies, url.as_object(), url.as_object()),
                );
            }
        }
        // The access guard proves this exact current jar image is still
        // the one already acknowledged. A response without cookie changes
        // need not rewrite the same secure snapshot on every request.
        if self.ready()? {
            return Ok(Receipt(Arc::new(AtomicU8::new(READY))));
        }
        self.checkpoint()
    }
    pub(super) fn object(&self) -> *mut Object {
        self.storage.as_object()
    }
    pub(super) fn ready(&self) -> Result<bool, Error> {
        if self.state.exhausted.load(Ordering::Acquire) {
            return Err(Error::Unavailable("native cookie revision"));
        }
        match self.state.status.load(Ordering::Acquire) {
            READY => {
                Ok(self.state.mutation.load(Ordering::Acquire) == self.state.durable.load(Ordering::Acquire))
            }
            LOADING => Ok(false),
            _ => Err(Error::Unavailable("native cookie storage")),
        }
    }
    /// A new request may retry unavailable Keychain I/O. Polling an old
    /// failed request never spins or repeatedly prompts the operating system.
    pub(super) fn prepare(&self) -> Result<bool, Error> {
        if self.state.status.compare_exchange(FAILED, LOADING, Ordering::AcqRel, Ordering::Acquire).is_ok() {
            self.state.wake();
        }
        self.ready()
    }
}
impl Drop for Jar {
    fn drop(&mut self) {
        self.state.closed.store(true, Ordering::Release);
        self.state.wake();
    }
}

struct ThreadStorage(Id<Object>);
// SAFETY: same Foundation sendable cookie wrapper as Jar; this owning Id
// is moved to its worker, which creates its own autorelease pools.
unsafe impl Send for ThreadStorage {}

unsafe extern "C" fn changed(context: *mut c_void) {
    // SAFETY: the wrapper retains exactly this Box<Arc<State>> until dealloc.
    let state = unsafe { &*context.cast::<Arc<State>>() };
    if !state.closed.load(Ordering::Acquire) {
        if state
            .mutation
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |value| value.checked_add(1))
            .is_err()
        {
            state.exhausted.store(true, Ordering::Release);
            state.status.store(FAILED, Ordering::Release);
        }
        state.wake();
    }
}
unsafe extern "C" fn release(context: *mut c_void) {
    // SAFETY: bridge dealloc (or failed creation) transfers the unique Box.
    drop(unsafe { Box::from_raw(context.cast::<Arc<State>>()) });
}
fn work(
    storage: ThreadStorage,
    state: Arc<State>,
    receive: mpsc::Receiver<Job>,
    service: String,
    mut backend: Box<dyn Backend>,
) {
    let mut loaded = false;
    #[cfg(test)]
    let mut barrier: Option<mpsc::Sender<Result<(), Error>>> = None;
    loop {
        if state.closed.load(Ordering::Acquire) {
            if let Ok(mut pending) = state.receipts.lock() {
                for receipt in
                    std::mem::take(&mut *pending).into_iter().filter_map(|receipt| receipt.upgrade())
                {
                    receipt.store(OWNER_CLOSED, Ordering::Release);
                }
            }
            break;
        }
        // A snapshot is taken only after these receipts were registered.
        // Newer mutations/receipts get another coalesced wake. One worker
        // serializes writes, so an older image cannot overwrite a newer ack.
        let receipts = match state.receipts.lock() {
            Ok(mut pending) => std::mem::take(&mut *pending),
            Err(_) => {
                state.status.store(FAILED, Ordering::Release);
                break;
            }
        };
        let result = autoreleasepool(|| {
            if !loaded {
                if let Some(bytes) = backend.load(&service)? {
                    let _access =
                        state.access.lock().map_err(|_| Error::Unavailable("native cookie access"))?;
                    // SAFETY: this slice stays live for synchronous decoding;
                    // the bridge validates its allowlisted secure archive
                    // before restoring only persistent, unexpired cookies.
                    let valid = unsafe {
                        ffi::desen_cookie_restore(storage.0.as_object(), bytes.as_ptr(), bytes.len())
                    };
                    if valid == 0 {
                        return Err(Error::Unavailable("native cookie archive"));
                    }
                }
                loaded = true;
            }
            // SAFETY: returned NSData owns a snapshot of persistent cookie
            // properties only. No cookie values cross into core.
            let (data, mutation) = {
                let _access = state.access.lock().map_err(|_| Error::Unavailable("native cookie access"))?;
                if state.exhausted.load(Ordering::Acquire) {
                    return Err(Error::Unavailable("native cookie revision"));
                }
                let mutation = state.mutation.load(Ordering::Acquire);
                // SAFETY: the wrapper is a live private Foundation cookie store.
                let raw = unsafe { ffi::desen_cookie_snapshot(storage.0.as_object()) };
                // SAFETY: snapshot returns an owned +1 NSData or nil.
                let data = unsafe { Id::<Object>::from_owned(raw) }
                    .ok_or(Error::Unavailable("native cookie snapshot"))?;
                (data, mutation)
            };
            // SAFETY: bridge returns NSData; its initialized bytes remain
            // alive until backend.store has finished, so no extra clone.
            let length: usize = unsafe { send(data.as_object(), sel!(c"length"), ()) };
            if length > super::super::credentials::KEYCHAIN_DATA_LIMIT {
                return Err(Error::Unavailable("native cookie storage limit"));
            }
            // SAFETY: data is the retained immutable NSData snapshot.
            let pointer: *const c_void = unsafe { send(data.as_object(), sel!(c"bytes"), ()) };
            let bytes = if length == 0 {
                &[][..]
            } else {
                if pointer.is_null() {
                    return Err(Error::Nil("cookie archive bytes"));
                }
                // SAFETY: non-null NSData storage has length initialized
                // bytes and remains owned by data through backend.store.
                unsafe { std::slice::from_raw_parts(pointer.cast::<u8>(), length) }
            };
            if state.closed.load(Ordering::Acquire) {
                return Err(Error::Closed("native cookie owner"));
            }
            backend.store(&service, bytes)?;
            state.durable.store(mutation, Ordering::Release);
            Ok(())
        });
        let completed = match &result {
            Ok(()) => READY,
            Err(Error::Closed(_)) => OWNER_CLOSED,
            Err(_) => FAILED,
        };
        state.status.store(completed, Ordering::Release);
        // This runs strictly after backend.store returned. Queueing a job,
        // taking a snapshot, or invoking a callback is not a durable receipt.
        for receipt in receipts.into_iter().filter_map(|receipt| receipt.upgrade()) {
            receipt.store(completed, Ordering::Release);
        }
        #[cfg(test)]
        if let Some(reply) = barrier.take() {
            let _ = reply.send(result);
        }
        match receive.recv() {
            Ok(Job::Changed) => {}
            #[cfg(test)]
            Ok(Job::Barrier(reply)) => {
                barrier = Some(reply);
            }
            Err(_) => break,
        }
    }
}

/// Match a WebSocket handshake against its HTTP origin while preserving
/// every other actual URL component through Foundation's URL components.
fn cookie_url(url: *mut Object) -> Result<Id<Object>, Error> {
    if url.is_null() {
        return Err(Error::Nil("native cookie URL"));
    }
    let class = ClassRef::get(c"NSURLComponents")?;
    // SAFETY: actual NSURL input and the documented BOOL argument.
    let raw: *mut Object = unsafe {
        send(class.as_object(), sel!(c"componentsWithURL:resolvingAgainstBaseURL:"), (url, ffi::NO))
    };
    // SAFETY: retain the returned live +0 URL components.
    let components =
        unsafe { Id::<Object>::retain(raw) }.ok_or(Error::Nil("native cookie URL components"))?;
    // SAFETY: components.scheme is NSString or nil.
    let scheme = unsafe {
        super::super::foundation::NSString::retained(send(components.as_object(), sel!(c"scheme"), ()))
    }
    .ok_or(Error::Nil("native cookie URL scheme"))?
    .to_string_lossy()
    .to_ascii_lowercase();
    let mapped = match scheme.as_str() {
        "wss" => Some("https"),
        "ws" => Some("http"),
        "https" | "http" => None,
        _ => return Err(Error::Unavailable("native cookie URL scheme")),
    };
    if let Some(mapped) = mapped {
        let scheme = super::super::foundation::NSString::new(mapped)?;
        // SAFETY: the live mutable components retain this NSString.
        unsafe {
            send::<_, ()>(components.as_object(), sel!(c"setScheme:"), (scheme.as_object(),));
        }
    }
    // SAFETY: Foundation reconstructs this actual URL, preserving path etc.
    let raw: *mut Object = unsafe { send(components.as_object(), sel!(c"URL"), ()) };
    // SAFETY: the URL getter returns nil or a live +0 NSURL.
    unsafe { Id::<Object>::retain(raw) }.ok_or(Error::Nil("native cookie URL"))
}

#[cfg(test)]
mod owner_lifetime_tests {
    use super::*;
    use crate::platform::foundation::NSString;
    use crate::platform::objc::{autoreleasepool, bool_of};

    #[derive(Clone, Default)]
    struct FixtureStore(Arc<Mutex<BTreeMap<String, Vec<u8>>>>);
    impl Backend for FixtureStore {
        fn load(&mut self, service: &str) -> Result<Option<Vec<u8>>, Error> {
            Ok(self.0.lock().unwrap().get(service).cloned())
        }
        fn store(&mut self, service: &str, bytes: &[u8]) -> Result<(), Error> {
            self.0.lock().unwrap().insert(service.to_string(), bytes.to_vec());
            Ok(())
        }
    }
    fn owner(root: &Path) -> Arc<Jar> {
        Jar::fixture_owner(root, Box::new(FixtureStore::default())).unwrap()
    }
    fn url() -> Id<Object> {
        super::super::checked_url("https://api.example.test/cookie-owner").unwrap()
    }
    fn install(jar: &Jar, header: &str) -> Id<Object> {
        let url = url();
        let value = NSString::new(header).unwrap();
        let key = NSString::new("Set-Cookie").unwrap();
        let dictionary = ClassRef::get(c"NSDictionary").unwrap();
        let cookie_class = ClassRef::get(c"NSHTTPCookie").unwrap();
        // SAFETY: live immutable headers and Foundation parsing; this
        // writes only the explicit fixture owner's private cookie jar.
        unsafe {
            let headers: *mut Object = send(
                dictionary.as_object(),
                sel!(c"dictionaryWithObject:forKey:"),
                (value.as_object(), key.as_object()),
            );
            let cookies: *mut Object = send(
                cookie_class.as_object(),
                sel!(c"cookiesWithResponseHeaderFields:forURL:"),
                (headers, url.as_object()),
            );
            let count: usize = send(cookies, sel!(c"count"), ());
            assert_eq!(count, 1, "the real Foundation fixture parser must accept one cookie");
            let cookie: *mut Object = send(cookies, sel!(c"objectAtIndex:"), (0usize,));
            let cookie = Id::<Object>::retain(cookie).unwrap();
            send::<_, ()>(jar.object(), sel!(c"setCookie:"), (cookie.as_object(),));
            cookie
        }
    }
    fn value(jar: &Jar, name: &str) -> Option<String> {
        let url = url();
        // SAFETY: Foundation performs URL filtering, never a home-grown
        // domain/path check or a request to a real server.
        unsafe {
            let cookies: *mut Object = send(jar.object(), sel!(c"cookiesForURL:"), (url.as_object(),));
            let count: usize = send(cookies, sel!(c"count"), ());
            for index in 0..count {
                let cookie: *mut Object = send(cookies, sel!(c"objectAtIndex:"), (index,));
                let actual = NSString::retained(send::<_, *mut Object>(cookie, sel!(c"name"), ())).unwrap();
                if actual.to_string_lossy() == name {
                    return NSString::retained(send::<_, *mut Object>(cookie, sel!(c"value"), ()))
                        .map(|text| text.to_string_lossy());
                }
            }
        }
        None
    }
    #[test]
    fn app_cookie_session_survives_a_gap_with_no_http_clients() {
        let root = std::env::temp_dir().join(format!("desen-cookie-no-clients-{}", std::process::id()));
        let other = root.join("another-real-fixture-owner");
        autoreleasepool(|| {
            let first = owner(&root);
            let cookie = install(&first, "desen_session=awake; Path=/; Secure; HttpOnly");
            // SAFETY: an actual Foundation cookie's BOOL getter.
            let session_only = unsafe { send(cookie.as_object(), sel!(c"isSessionOnly"), ()) };
            assert!(bool_of(session_only), "this fixture must really be a session-only cookie");
            assert_eq!(value(&first, "desen_session"), Some("awake".into()));
            drop(cookie);
            drop(first);
        });
        // No overlapping client, delegate, Jar Arc, NSURLSession or
        // autoreleased configuration remains alive from the first scope.
        autoreleasepool(|| {
            let reopened = owner(&root);
            assert_eq!(
                value(&reopened, "desen_session"),
                Some("awake".into()),
                "the app's process session must survive a zero-client gap"
            );
            let isolated = owner(&other);
            assert_eq!(
                value(&isolated, "desen_session"),
                None,
                "another actual app owner never receives that cookie"
            );
        });
    }
    #[test]
    fn persistent_cookie_codec_reloads_real_properties_and_does_not_resurrect_deletion() {
        autoreleasepool(|| {
            let root = std::env::temp_dir().join(format!("desen-cookie-image-{}", std::process::id()));
            let backend = FixtureStore::default();
            let first = Jar::with_backend(&root, Box::new(backend.clone())).unwrap();
            first.fixture_barrier().unwrap();
            let persistent = install(&first, "desen_persistent=kept; Max-Age=3600; Path=/; Secure; HttpOnly");
            let temporary = install(&first, "desen_session=gone; Path=/; Secure; HttpOnly");
            // SAFETY: both objects are actual parsed Foundation cookies.
            unsafe {
                assert!(!bool_of(send(persistent.as_object(), sel!(c"isSessionOnly"), ())));
                assert!(bool_of(send(temporary.as_object(), sel!(c"isSessionOnly"), ())));
                assert!(bool_of(send(persistent.as_object(), sel!(c"isSecure"), ())));
                assert!(bool_of(send(persistent.as_object(), sel!(c"isHTTPOnly"), ())));
            }
            first.fixture_barrier().unwrap();
            // A fresh private Foundation store uses only the durable opaque
            // backend bytes. This is codec/worker rehydration, not an actual
            // process restart or a real OS Keychain execution claim.
            let reloaded = Jar::with_backend(&root, Box::new(backend.clone())).unwrap();
            reloaded.fixture_barrier().unwrap();
            assert_eq!(value(&reloaded, "desen_persistent"), Some("kept".into()));
            assert_eq!(value(&reloaded, "desen_session"), None);
            // SAFETY: the reloaded Foundation cookie store and the parsed
            // cookie are retained; deleteCookie: accepts this cookie object.
            unsafe {
                send::<_, ()>(reloaded.object(), sel!(c"deleteCookie:"), (persistent.as_object(),));
            }
            reloaded.fixture_barrier().unwrap();
            let after_delete = Jar::with_backend(&root, Box::new(backend)).unwrap();
            after_delete.fixture_barrier().unwrap();
            assert_eq!(
                value(&after_delete, "desen_persistent"),
                None,
                "deletion overwrites the old durable image"
            );
            assert_eq!(value(&after_delete, "desen_session"), None);
        });
    }
    struct FailSwitch {
        data: FixtureStore,
        fail: Arc<AtomicBool>,
    }
    impl Backend for FailSwitch {
        fn load(&mut self, service: &str) -> Result<Option<Vec<u8>>, Error> {
            self.data.load(service)
        }
        fn store(&mut self, service: &str, bytes: &[u8]) -> Result<(), Error> {
            if self.fail.load(Ordering::Acquire) {
                Err(Error::Unavailable("fixture persistent store"))
            } else {
                self.data.store(service, bytes)
            }
        }
    }
    #[test]
    fn failed_persistent_write_has_typed_receipt_and_later_success_cannot_rewrite_it() {
        autoreleasepool(|| {
            let root = std::env::temp_dir().join(format!("desen-cookie-failed-ack-{}", std::process::id()));
            let fail = Arc::new(AtomicBool::new(false));
            let backend = FailSwitch { data: FixtureStore::default(), fail: fail.clone() };
            let jar = Jar::with_backend(&root, Box::new(backend)).unwrap();
            jar.fixture_barrier().unwrap();
            fail.store(true, Ordering::Release);
            let _cookie = install(&jar, "desen_persistent=ack-proof; Max-Age=3600; Path=/; Secure; HttpOnly");
            let rejected = jar.checkpoint().unwrap();
            assert!(jar.fixture_barrier().is_err(), "the actual fixture store operation must fail");
            assert_eq!(rejected.status(), ReceiptStatus::Failed(CookieFailure::Storage));
            fail.store(false, Ordering::Release);
            let accepted = jar.checkpoint().unwrap();
            jar.fixture_barrier().unwrap();
            assert_eq!(accepted.status(), ReceiptStatus::Durable);
            assert_eq!(
                rejected.status(),
                ReceiptStatus::Failed(CookieFailure::Storage),
                "a later successful write cannot rewrite an earlier failed receipt"
            );
        });
    }
}

#[cfg(test)]
mod transport_tests;
