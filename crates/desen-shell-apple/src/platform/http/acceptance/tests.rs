//! After-interface native callback tests. No network request is resumed:
//! actual Foundation suspended tasks/HTTP responses and copied completion
//! blocks enter the same host callbacks as transport. This is not a real
//! network/Keychain/process-restart execution claim.
use super::*;
use crate::platform::objc::autoreleasepool;
use std::sync::Condvar;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Default)]
struct Control {
    blocked: bool,
    fail: bool,
    entered: usize,
}
#[derive(Clone, Default)]
struct Backend {
    control: Arc<(Mutex<Control>, Condvar)>,
    bytes: Arc<Mutex<Option<Vec<u8>>>>,
}
impl cookies::Backend for Backend {
    fn load(&mut self, _: &str) -> Result<Option<Vec<u8>>, Error> {
        Ok(self.bytes.lock().unwrap().clone())
    }
    fn store(&mut self, _: &str, bytes: &[u8]) -> Result<(), Error> {
        let (lock, wake) = &*self.control;
        let mut control = lock.lock().unwrap();
        control.entered += 1;
        wake.notify_all();
        while control.blocked {
            control = wake.wait(control).unwrap();
        }
        let failed = control.fail;
        drop(control);
        if failed {
            Err(Error::Unavailable("fixture secure store failure"))
        } else {
            *self.bytes.lock().unwrap() = Some(bytes.to_vec());
            Ok(())
        }
    }
}
impl Backend {
    fn block(&self) -> usize {
        let mut control = self.control.0.lock().unwrap();
        control.blocked = true;
        control.entered
    }
    fn entered_after(&self, previous: usize) {
        let (lock, wake) = &*self.control;
        let control = lock.lock().unwrap();
        let (control, timed) = wake
            .wait_timeout_while(control, Duration::from_secs(5), |control| control.entered <= previous)
            .unwrap();
        assert!(
            !timed.timed_out() && control.entered > previous,
            "the real worker must enter the controlled store operation"
        );
    }
    fn release(&self, fail: bool) {
        let mut control = self.control.0.lock().unwrap();
        control.fail = fail;
        control.blocked = false;
        self.control.1.notify_all();
    }
}
#[derive(Default)]
struct Signal {
    allow: AtomicUsize,
    cancel: AtomicUsize,
    redirect_cookie: Mutex<Option<String>>,
}
#[repr(C)]
struct Descriptor {
    reserved: usize,
    size: usize,
    copy: unsafe extern "C" fn(*mut Literal, *const Literal),
    dispose: unsafe extern "C" fn(*const Literal),
    signature: *const std::ffi::c_char,
}
#[repr(C)]
struct Literal {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: *const c_void,
    descriptor: &'static Descriptor,
    context: *const Signal,
}
// SAFETY: descriptors point only to immutable static signatures/functions.
unsafe impl Sync for Descriptor {}
static HEAD: Descriptor =
    Descriptor { reserved: 0, size: size_of::<Literal>(), copy, dispose, signature: c"v16@?0Q8".as_ptr() };
static REDIRECT: Descriptor =
    Descriptor { reserved: 0, size: size_of::<Literal>(), copy, dispose, signature: c"v16@?0@8".as_ptr() };
unsafe extern "C" fn copy(dst: *mut Literal, src: *const Literal) {
    // SAFETY: each actual Block_copy owns another Arc until dispose.
    unsafe {
        (*dst).context = (*src).context;
        Arc::increment_strong_count((*dst).context);
    }
}
unsafe extern "C" fn dispose(block: *const Literal) {
    // SAFETY: one release per copied block, independent of the stack Arc.
    unsafe {
        Arc::decrement_strong_count((*block).context);
    }
}
extern "C" fn response(block: *const c_void, disposition: usize) {
    // SAFETY: the fixture block's actual descriptor owns this Signal Arc.
    let signal = unsafe { &*(*block.cast::<Literal>()).context };
    if disposition == 1 {
        signal.allow.fetch_add(1, Ordering::SeqCst);
    } else {
        signal.cancel.fetch_add(1, Ordering::SeqCst);
    }
}
extern "C" fn redirected(block: *const c_void, request: Obj) {
    // SAFETY: the actual retained block owns its context through invocation.
    let signal = unsafe { &*(*block.cast::<Literal>()).context };
    if request.is_null() {
        signal.cancel.fetch_add(1, Ordering::SeqCst);
        return;
    }
    signal.allow.fetch_add(1, Ordering::SeqCst);
    let key = NSString::new("Cookie").unwrap();
    // SAFETY: the real accepted mutable NSURLRequest exposes this getter.
    let value =
        unsafe { NSString::retained(send(request, sel!(c"valueForHTTPHeaderField:"), (key.as_object(),))) };
    *signal.redirect_cookie.lock().unwrap() = value.map(|value| value.to_string_lossy());
}
fn with_completion(signal: Arc<Signal>, redirect: bool, f: impl FnOnce(Completion)) {
    let mut block = Literal {
        isa: std::ptr::addr_of!(ffi::_NSConcreteStackBlock).cast(),
        flags: (1 << 25) | (1 << 30),
        reserved: 0,
        invoke: if redirect { redirected as *const c_void } else { response as *const c_void },
        descriptor: if redirect { &REDIRECT } else { &HEAD },
        context: Arc::as_ptr(&signal),
    };
    f(Completion((&mut block as *mut Literal).cast()));
}
fn fixture(name: &str) -> (HttpClient, Arc<cookies::Jar>, Backend) {
    let root = std::env::temp_dir().join(format!("desen-cookie-acceptance-{}-{name}", std::process::id()));
    let backend = Backend::default();
    let jar = cookies::Jar::with_backend(&root, Box::new(backend.clone())).unwrap();
    jar.fixture_barrier().unwrap();
    let mut client = HttpClient::default();
    client.owner = Some(super::super::super::credentials::Namespace::for_data_root(&root).unwrap());
    client.shared.lock().unwrap().cookie_jar = Some(jar.clone());
    client.ensure_session().unwrap();
    (client, jar, backend)
}
fn request(url: &str) -> Id<Object> {
    let url = checked_url(url).unwrap();
    let class = ClassRef::get(c"NSMutableURLRequest").unwrap();
    // SAFETY: a real mutable request, not resumed or passed to a service.
    let raw: Obj = unsafe { send(class.as_object(), sel!(c"requestWithURL:"), (url.as_object(),)) };
    // SAFETY: the autoreleased Foundation request remains live in this pool;
    // retain gives the fixture its own reference beyond this helper.
    unsafe { Id::<Object>::retain(raw) }.unwrap()
}
fn suspended(client: &mut HttpClient, logical: u64, socket: bool) -> Id<NSURLSessionTask> {
    let request = request("https://api.example.test/cookie-owner");
    // SAFETY: Foundation allocates a real, initially suspended task and its
    // actual taskIdentifier. No synthetic native task identity is used.
    let raw: Obj = unsafe {
        send(
            client.session.as_ref().unwrap().as_object(),
            if socket { sel!(c"webSocketTaskWithRequest:") } else { sel!(c"dataTaskWithRequest:") },
            (request.as_object(),),
        )
    };
    // SAFETY: the session factory returned this live NSURLSessionTask subclass;
    // retain establishes an owned reference while it is still suspended.
    let task = unsafe { Id::<NSURLSessionTask>::retain(raw.cast()) }.unwrap();
    let native = task_id(task.as_object());
    client.tasks.insert(logical, task.clone());
    let mut shared = client.shared.lock().unwrap();
    shared.active.insert(
        native,
        InFlight {
            request: logical,
            deadline: Some(Instant::now() + Duration::from_secs(30)),
            headed: false,
            bytes: 0,
            download: false,
        },
    );
    shared.generations.insert(native, Arc::new(()));
    shared.cookie_tasks.insert(native);
    if socket {
        shared.sockets.insert(native);
    }
    task
}
fn http_response(status: isize, tag: &str) -> Id<Object> {
    let url = checked_url("https://api.example.test/cookie-owner").unwrap();
    let class = ClassRef::get(c"NSMutableDictionary").unwrap();
    let response = ClassRef::get(c"NSHTTPURLResponse").unwrap();
    // SAFETY: actual native header dictionary, no network or account data.
    let fields: Obj = unsafe { send(class.as_object(), sel!(c"dictionary"), ()) };
    for (key, value) in [
        ("Content-Type", "application/json".to_string()),
        ("X-Request-Id", tag.to_string()),
        ("Set-Cookie", format!("fixture_cookie={tag}; Max-Age=3600; Path=/; Secure; HttpOnly")),
    ] {
        let key = NSString::new(key).unwrap();
        let value = NSString::new(&value).unwrap();
        // SAFETY: fields is the mutable dictionary above; both NSString
        // arguments are live and the dictionary retains its inserted pair.
        unsafe {
            send::<_, ()>(fields, sel!(c"setObject:forKey:"), (value.as_object(), key.as_object()));
        }
    }
    let version = NSString::new("HTTP/1.1").unwrap();
    // SAFETY: real Foundation response construction with the documented ABI.
    let raw: Obj = unsafe {
        let allocated: Obj = send(response.as_object(), sel!(c"alloc"), ());
        send(
            allocated,
            sel!(c"initWithURL:statusCode:HTTPVersion:headerFields:"),
            (url.as_object(), status, version.as_object(), fields),
        )
    };
    // SAFETY: init returned nil or the response's owned +1 reference.
    unsafe { Id::<Object>::from_owned(raw) }.unwrap()
}
fn head(client: &HttpClient, task: &Id<NSURLSessionTask>, response: &Id<Object>, signal: Arc<Signal>) {
    with_completion(signal, false, |completion| {
        super::super::head(
            client.delegate.as_ref().unwrap().as_object(),
            sel!(c"URLSession:dataTask:didReceiveResponse:completionHandler:"),
            client.session.as_ref().unwrap().as_object(),
            task.as_object(),
            response.as_object(),
            completion,
        );
    });
}
fn counts(signal: &Signal) -> (usize, usize) {
    (signal.allow.load(Ordering::SeqCst), signal.cancel.load(Ordering::SeqCst))
}

#[test]
fn native_cookie_head_waits_for_the_real_store_ack_and_keeps_stream_unread() {
    autoreleasepool(|| {
        let (mut client, jar, backend) = fixture("head");
        let task = suspended(&mut client, 3101, false);
        let native = task_id(task.as_object());
        client.shared.lock().unwrap().streams.insert(native);
        let signal = Arc::new(Signal::default());
        let before = backend.block();
        head(&client, &task, &http_response(200, "head-proof"), signal.clone());
        backend.entered_after(before);
        assert!(client.pending());
        assert!(client.take().is_empty(), "no Head, body or terminal success before persistence");
        assert_eq!(counts(&signal), (0, 0), "Foundation response disposition is still held");
        let parallel = request("https://api.example.test/parallel");
        assert!(
            !jar.apply_request(parallel.as_object()).unwrap(),
            "a parallel request cannot copy an unacknowledged jar state"
        );
        {
            let shared = client.shared.lock().unwrap();
            assert!(!shared.active[&native].headed);
            assert!(shared.paused.is_empty());
        }
        backend.release(false);
        jar.fixture_barrier().unwrap();
        let replies = client.take();
        assert!(
            matches!(replies.as_slice(), [Response { request: 3101, part: ResponsePart::Head { status: 200, headers } }] if headers.iter().any(|h|h.name.eq_ignore_ascii_case("x-request-id")&&h.value=="head-proof") && !headers.iter().any(|h|h.name.eq_ignore_ascii_case("set-cookie")||h.name.eq_ignore_ascii_case("set-cookie2")))
        );
        assert_eq!(counts(&signal), (1, 0));
        assert!(jar.apply_request(parallel.as_object()).unwrap());
        assert!(client.shared.lock().unwrap().active[&native].headed);
        drop(client.close());
    });
}
#[test]
fn native_failed_cookie_store_cancels_the_actual_response_and_never_accepts_it() {
    autoreleasepool(|| {
        let (mut client, jar, backend) = fixture("failure");
        let task = suspended(&mut client, 3102, false);
        let signal = Arc::new(Signal::default());
        let before = backend.block();
        head(&client, &task, &http_response(200, "failure-proof"), signal.clone());
        backend.entered_after(before);
        let receipt = client.shared.lock().unwrap().cookie_gates[&task_id(task.as_object())].receipt.clone();
        assert!(client.take().is_empty());
        backend.release(true);
        assert!(jar.fixture_barrier().is_err());
        assert_eq!(receipt.status(), cookies::ReceiptStatus::Failed(cookies::CookieFailure::Storage));
        assert!(matches!(
            client.take().as_slice(),
            [Response { request: 3102, part: ResponsePart::Error { reason: NetworkFailure::Network } }]
        ));
        assert_eq!(counts(&signal), (0, 1));
        assert!(!client.take_cookie_errors().is_empty());
        backend.release(false);
        jar.fixture_barrier().unwrap();
        assert_eq!(receipt.status(), cookies::ReceiptStatus::Failed(cookies::CookieFailure::Storage));
        assert!(client.take().is_empty());
        drop(client.close());
    });
}
#[test]
fn native_cancel_then_reused_logical_request_cannot_accept_the_old_cookie_response() {
    autoreleasepool(|| {
        let (mut client, jar, backend) = fixture("reuse");
        let old = suspended(&mut client, 3103, false);
        let old_signal = Arc::new(Signal::default());
        let before = backend.block();
        head(&client, &old, &http_response(200, "old"), old_signal.clone());
        backend.entered_after(before);
        client.cancel(3103);
        assert_eq!(counts(&old_signal), (0, 1));
        let current = suspended(&mut client, 3103, false);
        assert_ne!(task_id(old.as_object()), task_id(current.as_object()));
        let current_signal = Arc::new(Signal::default());
        head(&client, &current, &http_response(200, "current"), current_signal.clone());
        assert!(client.take().is_empty());
        backend.release(false);
        jar.fixture_barrier().unwrap();
        assert!(
            matches!(client.take().as_slice(), [Response { request: 3103, part: ResponsePart::Head { headers, .. } }] if headers.iter().any(|h|h.name.eq_ignore_ascii_case("x-request-id")&&h.value=="current"))
        );
        assert_eq!(counts(&old_signal), (0, 1));
        assert_eq!(counts(&current_signal), (1, 0));
        drop(client.close());
    });
}
#[test]
fn native_cookie_gate_timeout_and_close_cancel_their_real_blocks_once() {
    autoreleasepool(|| {
        for timeout in [true, false] {
            let (mut client, jar, backend) = fixture(if timeout { "timeout" } else { "close" });
            let task = suspended(&mut client, 3104, false);
            let signal = Arc::new(Signal::default());
            let before = backend.block();
            head(&client, &task, &http_response(200, "close-proof"), signal.clone());
            backend.entered_after(before);
            if timeout {
                client.shared.lock().unwrap().active.get_mut(&task_id(task.as_object())).unwrap().deadline =
                    Some(Instant::now());
                assert!(matches!(
                    client.take().as_slice(),
                    [Response {
                        request: 3104,
                        part: ResponsePart::Error { reason: NetworkFailure::Timeout }
                    }]
                ));
            } else {
                drop(client.close());
            }
            assert_eq!(counts(&signal), (0, 1));
            backend.release(false);
            jar.fixture_barrier().unwrap();
            assert!(client.take().is_empty());
            assert_eq!(counts(&signal), (0, 1));
            drop(client.close());
        }
    });
}
#[test]
fn native_redirect_waits_for_ack_and_regenerates_host_cookie_header() {
    autoreleasepool(|| {
        let (mut client, jar, backend) = fixture("redirect");
        let task = suspended(&mut client, 3105, false);
        let proposed = request("https://api.example.test/after-redirect");
        let response = http_response(302, "redirect-proof");
        let signal = Arc::new(Signal::default());
        let before = backend.block();
        with_completion(signal.clone(), true, |completion| {
            super::super::redirect(
                client.delegate.as_ref().unwrap().as_object(),
                sel!(c"URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:"),
                client.session.as_ref().unwrap().as_object(),
                task.as_object(),
                response.as_object(),
                proposed.as_object(),
                completion,
            );
        });
        backend.entered_after(before);
        assert!(client.take().is_empty());
        assert_eq!(counts(&signal), (0, 0));
        backend.release(false);
        jar.fixture_barrier().unwrap();
        assert!(client.take().is_empty());
        assert_eq!(counts(&signal), (1, 0));
        assert!(
            signal
                .redirect_cookie
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|value| value.contains("fixture_cookie=redirect-proof"))
        );
        assert!(!client.shared.lock().unwrap().active[&task_id(task.as_object())].headed);
        drop(client.close());
    });
}
#[test]
fn native_socket_never_starts_initial_or_receive_on_failed_cookie_ack() {
    autoreleasepool(|| {
        let (mut client, jar, backend) = fixture("socket");
        let task = suspended(&mut client, 3106, true);
        let native = task_id(task.as_object());
        client.shared.lock().unwrap().socket_initial.insert(native, b"{\"fixture\":true}".to_vec());
        let response = http_response(101, "socket-proof");
        let before = backend.block();
        // Same actual socket-open producer, with a real Foundation task and
        // handshake response. No receive or initial method is mocked as success.
        assert!(super::socket_open(
            client.delegate.as_ref().unwrap().as_object(),
            task.as_object(),
            response.as_object()
        ));
        backend.entered_after(before);
        assert!(client.take().is_empty());
        {
            let shared = client.shared.lock().unwrap();
            assert!(!shared.active[&native].headed);
            assert!(shared.socket_initial.contains_key(&native));
            assert!(shared.socket_reads.is_empty());
        }
        backend.release(true);
        assert!(jar.fixture_barrier().is_err());
        assert!(matches!(
            client.take().as_slice(),
            [Response { request: 3106, part: ResponsePart::Error { reason: NetworkFailure::Network } }]
        ));
        {
            let shared = client.shared.lock().unwrap();
            assert!(shared.socket_reads.is_empty());
            assert!(!shared.socket_initial.contains_key(&native));
        }
        drop(client.close());
    });
}
