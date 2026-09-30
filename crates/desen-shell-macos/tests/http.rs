//! Real Foundation tasks with an in-process NSURLProtocol fixture. No
//! network, port, visible window or new product API is needed for these tests.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout)]

#[cfg(target_os = "macos")]
mod native {
    use std::cell::{Cell, RefCell};
    use std::ffi::{CStr, CString, c_void};
    use std::rc::Rc;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    use desen_core::engine::Reply;
    use desen_frame::{
        Frame, Header, HttpBody, HttpMethod, HttpRequest, InputKind, LoadResult, Message, MessageBody,
        NetworkFailure, Request, Response, ResponsePart, TickOutput,
    };
    use desen_shell::host::{Core, Host};
    use desen_shell::raster::Raster;
    use desen_shell_macos::platform::app;
    use desen_shell_macos::platform::appkit::NSWindow;
    use desen_shell_macos::platform::ffi::{self, BOOL, Class, Object};
    use desen_shell_macos::platform::foundation::NSArray;
    use desen_shell_macos::platform::foundation::{NSDate, NSString};
    use desen_shell_macos::platform::objc::{
        ClassBuilder, ClassRef, Id, MainThread, Message as _, NSRect, NSSize, Sel, autoreleasepool, method,
        send, to_bool,
    };
    use desen_shell_macos::platform::view::{DesenView, ViewState};
    use desen_shell_macos::runtime::clock::Clock;
    use desen_shell_macos::runtime::load::Archives;
    use desen_shell_macos::runtime::session::Session;
    use desen_shell_macos::runtime::storage::DataDir;

    #[link(name = "objc")]
    unsafe extern "C" {
        fn object_getClass(object: *mut Object) -> *const Class;
        fn method_getImplementation(method: *mut ffi::Method) -> ffi::Imp;
        fn method_setImplementation(method: *mut ffi::Method, implementation: ffi::Imp) -> ffi::Imp;
    }

    static REQUESTS: AtomicUsize = AtomicUsize::new(0);
    static CONFIGURATION: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
    #[derive(Debug, PartialEq)]
    struct Sent {
        method: String,
        header: String,
        body: Vec<u8>,
        cookies: bool,
        cache: usize,
    }
    static SENT: Mutex<Option<Sent>> = Mutex::new(None);

    extern "C" fn configuration(this: *mut Object, command: Sel) -> *mut Object {
        // SAFETY: the saved class IMP is the exact +ephemeralSessionConfiguration
        // signature. This test process replaces it only before creating a session.
        let config = unsafe {
            let original: unsafe extern "C" fn(*mut Object, Sel) -> *mut Object =
                std::mem::transmute(CONFIGURATION.load(Ordering::Relaxed));
            original(this, command)
        };
        let protocols = NSArray::of(&[ClassRef::get(c"DesenHttpFixture").unwrap().as_object()]).unwrap();
        // SAFETY: NSURLSessionConfiguration copies the valid protocol-class array.
        unsafe { send::<_, ()>(config, sel(c"setProtocolClasses:"), (protocols.as_object(),)) };
        config
    }

    fn sel(value: &CStr) -> Sel {
        Sel::register(value)
    }

    fn property(object: *mut Object, key: &CStr) -> Option<String> {
        // SAFETY: these fixture properties are declared NSString or nil.
        unsafe { NSString::retained(send::<_, *mut Object>(object, sel(key), ())) }
            .map(|s| s.to_string_lossy())
    }

    fn path(protocol: *mut Object) -> String {
        // SAFETY: NSURLProtocol's request and its NSURL are live in a callback.
        let url = unsafe {
            let request: *mut Object = send(protocol, sel(c"request"), ());
            send::<_, *mut Object>(request, sel(c"URL"), ())
        };
        property(url, c"path").unwrap()
    }

    extern "C" fn can_init(_this: *mut Object, _sel: Sel, request: *mut Object) -> BOOL {
        // SAFETY: NSURLProtocol supplies a live NSURLRequest.
        let url = unsafe { send::<_, *mut Object>(request, sel(c"URL"), ()) };
        to_bool(property(url, c"host").as_deref() == Some("desen.test"))
    }

    extern "C" fn canonical(_this: *mut Object, _sel: Sel, request: *mut Object) -> *mut Object {
        request
    }

    extern "C" fn start(this: *mut Object, _sel: Sel) {
        REQUESTS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: this Foundation worker owns the protocol's live request.
        // Foundation strings/data/streams can be read here; no AppKit or Rc.
        unsafe {
            let request: *mut Object = send(this, sel(c"request"), ());
            let name = NSString::new("X-Sent").unwrap();
            let header: *mut Object = send(request, sel(c"valueForHTTPHeaderField:"), (name.as_object(),));
            let body: *mut Object = send(request, sel(c"HTTPBody"), ());
            let mut bytes = Vec::new();
            if !body.is_null() {
                let len: usize = send(body, sel(c"length"), ());
                let ptr: *const c_void = send(body, sel(c"bytes"), ());
                if len != 0 {
                    bytes.extend_from_slice(std::slice::from_raw_parts(ptr.cast::<u8>(), len));
                }
            } else {
                let stream: *mut Object = send(request, sel(c"HTTPBodyStream"), ());
                if !stream.is_null() {
                    send::<_, ()>(stream, sel(c"open"), ());
                    let mut buffer = [0u8; 256];
                    loop {
                        let count: isize = send(
                            stream,
                            sel(c"read:maxLength:"),
                            (buffer.as_mut_ptr().cast::<c_void>(), buffer.len()),
                        );
                        if count <= 0 {
                            break;
                        }
                        bytes.extend_from_slice(&buffer[..count as usize]);
                    }
                    send::<_, ()>(stream, sel(c"close"), ());
                }
            }
            *SENT.lock().unwrap() = Some(Sent {
                method: property(request, c"HTTPMethod").unwrap(),
                header: NSString::retained(header).unwrap().to_string_lossy(),
                body: bytes,
                cookies: send::<_, BOOL>(request, sel(c"HTTPShouldHandleCookies"), ()) != ffi::NO,
                cache: send(request, sel(c"cachePolicy"), ()),
            });
        }
        // SAFETY: our protocol selector takes one object and returns void;
        // Foundation schedules it on the process main thread. It retains this
        // receiver while queued; no Rc state crosses from Foundation's worker.
        unsafe {
            send::<_, ()>(
                this,
                sel(c"performSelectorOnMainThread:withObject:waitUntilDone:"),
                (sel(c"fixtureStart:"), std::ptr::null_mut::<Object>(), to_bool(false)),
            )
        };
    }

    extern "C" fn stop(_this: *mut Object, _sel: Sel) {
        // Intentionally leave queued fixture deliveries alive: cancellation
        // must tolerate native callbacks that were already in flight.
    }

    fn after(this: *mut Object, selector: &CStr, seconds: f64) {
        // SAFETY: these fixture selectors take one timer and return void;
        // the one-shot timer retains the protocol until its callback.
        unsafe {
            let class = ClassRef::get(c"NSTimer").unwrap();
            send::<_, *mut Object>(
                class.as_object(),
                sel(c"scheduledTimerWithTimeInterval:target:selector:userInfo:repeats:"),
                (seconds, this, sel(selector), std::ptr::null_mut::<Object>(), to_bool(false)),
            );
        }
    }

    extern "C" fn begin(this: *mut Object, _sel: Sel, _object: *mut Object) {
        if path(this) == "/wait" {
            after(this, c"fixtureHead:", 0.25);
        } else {
            head(this, sel(c"fixtureHead:"), std::ptr::null_mut());
        }
    }

    extern "C" fn head(this: *mut Object, _sel: Sel, _object: *mut Object) {
        // SAFETY: live NSURLProtocol and request; each selector follows the
        // Foundation header declaration. The response initializer returns +1.
        unsafe {
            let request: *mut Object = send(this, sel(c"request"), ());
            let url: *mut Object = send(request, sel(c"URL"), ());
            let version = NSString::new("HTTP/1.1").unwrap();
            let header_name = NSString::new("X-Fixture").unwrap();
            let header_value = NSString::new("native").unwrap();
            let mime_name = NSString::new("Content-Type").unwrap();
            let mime_value = NSString::new("application/octet-stream").unwrap();
            let names = [header_name.as_object(), mime_name.as_object()];
            let values = [header_value.as_object(), mime_value.as_object()];
            let dictionary: *mut Object = send(
                ClassRef::get(c"NSDictionary").unwrap().as_object(),
                sel(c"dictionaryWithObjects:forKeys:count:"),
                (values.as_ptr(), names.as_ptr(), names.len()),
            );
            let raw: *mut Object =
                send(ClassRef::get(c"NSHTTPURLResponse").unwrap().as_object(), sel(c"alloc"), ());
            let response = Id::<Object>::from_owned(send(
                raw,
                sel(c"initWithURL:statusCode:HTTPVersion:headerFields:"),
                (url, 201isize, version.as_object(), dictionary),
            ))
            .unwrap();
            let client: *mut Object = send(this, sel(c"client"), ());
            send::<_, ()>(
                client,
                sel(c"URLProtocol:didReceiveResponse:cacheStoragePolicy:"),
                (this, response.as_ptr(), 2usize),
            );
            // NSURLProtocol's loading client flushes the response with its
            // first data. The rest stays delayed to exercise a live stream
            // after the head deadline has already expired.
            let byte = b"h";
            let data: *mut Object = send(
                ClassRef::get(c"NSData").unwrap().as_object(),
                sel(c"dataWithBytes:length:"),
                (byte.as_ptr().cast::<c_void>(), byte.len()),
            );
            send::<_, ()>(client, sel(c"URLProtocol:didLoadData:"), (this, data));
        }
        if matches!(path(this).as_str(), "/slow" | "/cancel" | "/close") {
            after(this, c"fixtureEnd:", 0.25);
        } else {
            end(this, sel(c"fixtureEnd:"), std::ptr::null_mut());
        }
    }

    extern "C" fn end(this: *mut Object, _sel: Sel, _object: *mut Object) {
        // SAFETY: NSData copies these slices. NSURLProtocolClient takes the
        // protocol, a data object, and eventually the completion notification.
        unsafe {
            let client: *mut Object = send(this, sel(c"client"), ());
            for bytes in [b"el".as_slice(), b"lo\0".as_slice()] {
                let data: *mut Object = send(
                    ClassRef::get(c"NSData").unwrap().as_object(),
                    sel(c"dataWithBytes:length:"),
                    (bytes.as_ptr().cast::<c_void>(), bytes.len()),
                );
                send::<_, ()>(client, sel(c"URLProtocol:didLoadData:"), (this, data));
            }
            send::<_, ()>(client, sel(c"URLProtocolDidFinishLoading:"), (this,));
        }
    }

    fn register() {
        let mut class =
            ClassBuilder::new(c"DesenHttpFixture", ClassRef::get(c"NSURLProtocol").unwrap()).unwrap();
        for method in [
            method(c"startLoading", start as extern "C" fn(*mut Object, Sel)),
            method(c"stopLoading", stop as extern "C" fn(*mut Object, Sel)),
            method(c"fixtureStart:", begin as extern "C" fn(*mut Object, Sel, *mut Object)),
            method(c"fixtureHead:", head as extern "C" fn(*mut Object, Sel, *mut Object)),
            method(c"fixtureEnd:", end as extern "C" fn(*mut Object, Sel, *mut Object)),
        ] {
            // SAFETY: the exact signatures above define every fixture selector.
            unsafe { class.add_method(&method) }.unwrap();
        }
        let class = class.register();
        // SAFETY: runtime metaclasses own class methods. Registration is not
        // concurrent with any use of this fixture class, and copies encodings.
        unsafe {
            let meta = object_getClass(class.as_object());
            for method in [
                method(
                    c"canInitWithRequest:",
                    can_init as extern "C" fn(*mut Object, Sel, *mut Object) -> BOOL,
                ),
                method(
                    c"canonicalRequestForRequest:",
                    canonical as extern "C" fn(*mut Object, Sel, *mut Object) -> *mut Object,
                ),
            ] {
                let encoding = CString::new(method.types).unwrap();
                assert!(
                    ffi::class_addMethod(
                        meta.cast_mut(),
                        ffi::sel_registerName(method.sel.as_ptr()),
                        method.imp,
                        encoding.as_ptr()
                    ) != ffi::NO
                );
            }
            assert!(
                send::<_, BOOL>(
                    ClassRef::get(c"NSURLProtocol").unwrap().as_object(),
                    sel(c"registerClass:"),
                    (class.as_ptr(),)
                ) != ffi::NO
            );
            // Explicit protocolClasses intercept every test request before any
            // network operation. Global NSURLProtocol registration alone is not
            // used by NSURLSession. The test still uses only base public APIs.
            let config_class = ClassRef::get(c"NSURLSessionConfiguration").unwrap();
            let meta = object_getClass(config_class.as_object());
            let selector = ffi::sel_registerName(c"ephemeralSessionConfiguration".as_ptr());
            let existing = ffi::class_getInstanceMethod(meta, selector);
            assert!(!existing.is_null());
            let original = method_getImplementation(existing.cast_mut());
            CONFIGURATION.store(original as *const () as *mut c_void, Ordering::Relaxed);
            let replacement = method(
                c"ephemeralSessionConfiguration",
                configuration as extern "C" fn(*mut Object, Sel) -> *mut Object,
            );
            method_setImplementation(existing.cast_mut(), replacement.imp);
        }
    }

    #[derive(Default)]
    struct Recording {
        messages: RefCell<Vec<Message>>,
        requests: RefCell<Vec<Request>>,
        cancel_on_head: Cell<bool>,
        drops: Cell<usize>,
    }

    struct Recorder(Rc<Recording>);
    impl Core for Recorder {
        fn send(&mut self, message: Message) -> Reply {
            let reply = match &message.body {
                MessageBody::Load(_) => {
                    Reply::Load(LoadResult { hash: [0; 32], ok: true, reason: None, diagnostics: vec![] })
                }
                MessageBody::Tick => Reply::Tick(Box::new(TickOutput {
                    requests: std::mem::take(&mut *self.0.requests.borrow_mut()),
                    ..TickOutput::default()
                })),
                MessageBody::Response(Response { request, part: ResponsePart::Head { .. } })
                    if self.0.cancel_on_head.replace(false) =>
                {
                    self.0.requests.borrow_mut().push(Request::HttpCancel { id: *request });
                    self.0.requests.borrow_mut().push(Request::Http(request_for(2, "/fast", 1000)));
                    Reply::None
                }
                _ => Reply::None,
            };
            self.0.messages.borrow_mut().push(message);
            reply
        }
    }
    impl Drop for Recorder {
        fn drop(&mut self) {
            self.0.drops.set(self.0.drops.get() + 1);
        }
    }

    struct NoRaster;
    impl Raster for NoRaster {
        fn render(&mut self, _: &Frame, _: &mut [u8]) {}
    }

    fn request_for(id: u64, path: &str, timeout: u32) -> HttpRequest {
        HttpRequest {
            id,
            method: HttpMethod::Post,
            url: format!("https://desen.test{path}"),
            headers: vec![Header { name: "X-Sent".into(), value: "bytes".into() }],
            body: Some(HttpBody::Bytes(b"request\0bytes".to_vec())),
            credentials: vec![],
            cookies: false,
            stream: None,
            timeout,
        }
    }

    fn run_loop(seconds: f64) {
        let until = Instant::now() + Duration::from_secs_f64(seconds);
        while Instant::now() < until {
            let date = NSDate::from_now(0.01).unwrap();
            // SAFETY: NSRunLoop's runUntilDate: pumps the current main run loop.
            unsafe {
                let loop_: *mut Object =
                    send(ClassRef::get(c"NSRunLoop").unwrap().as_object(), sel(c"currentRunLoop"), ());
                send::<_, ()>(loop_, sel(c"runUntilDate:"), (date.as_object(),));
            }
        }
    }

    fn responses(recording: &Recording, id: u64) -> Vec<ResponsePart> {
        recording
            .messages
            .borrow()
            .iter()
            .filter_map(|message| match &message.body {
                MessageBody::Response(response) if response.request == id => Some(response.part.clone()),
                _ => None,
            })
            .collect()
    }

    fn wait(recording: &Recording, id: u64, terminal: bool) {
        let until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < until {
            let parts = responses(recording, id);
            if if terminal {
                parts.iter().any(|p| matches!(p, ResponsePart::End | ResponsePart::Error { .. }))
            } else {
                !parts.is_empty()
            } {
                return;
            }
            run_loop(0.01);
        }
    }

    fn view(
        mt: MainThread,
        recording: &Rc<Recording>,
        label: &str,
    ) -> (Id<DesenView>, Id<NSWindow>, std::path::PathBuf) {
        let data = std::env::temp_dir().join(format!("desen-http-{}-{label}", std::process::id()));
        let host = Host::new(Box::new(Recorder(recording.clone())), Box::new(NoRaster), Box::new(NoRaster));
        let session = Session::with_host(
            host,
            0.0,
            Archives { given: Some(vec![]), bundled: None },
            DataDir::new(data.clone()),
        );
        let view = DesenView::new(
            mt,
            NSRect::new(0.0, 0.0, 100.0, 100.0),
            ViewState::new(session, Clock::new(), None).without_pointer_tracking(),
        )
        .unwrap();
        let window = NSWindow::new(
            mt,
            NSSize { width: 100.0, height: 100.0 },
            NSSize { width: 100.0, height: 100.0 },
            "HTTP test",
        )
        .unwrap();
        view.attach(&window).unwrap();
        assert!(view.launch(&window, 1, false));
        // The fixture window stays hidden. Report its real occlusion through
        // the same callback as AppKit, so messages tick without a display vsync.
        // SAFETY: the live view implements this ordinary delegate selector.
        unsafe {
            send::<_, ()>(
                view.as_object(),
                sel(c"windowDidChangeOcclusionState:"),
                (std::ptr::null_mut::<Object>(),),
            )
        };
        (view, window, data)
    }

    fn cleanup(view: Id<DesenView>, window: Id<NSWindow>, data: &std::path::Path) {
        // SAFETY: this live view implements the ordinary window-close callback.
        unsafe {
            send::<_, ()>(view.as_object(), sel(c"windowWillClose:"), (std::ptr::null_mut::<Object>(),))
        };
        window.remove_content_view();
        drop(view);
        drop(window);
        let _ = std::fs::remove_dir_all(data);
    }

    fn success(parts: &[ResponsePart]) {
        assert!(
            matches!(parts.first(), Some(ResponsePart::Head { status: 201, headers }) if headers.iter().any(|h| h.name.eq_ignore_ascii_case("x-fixture") && h.value == "native")),
            "actual Foundation head must reach Session: {parts:?}"
        );
        assert_eq!(parts.last(), Some(&ResponsePart::End));
        assert_eq!(parts.iter().filter(|p| matches!(p, ResponsePart::Head { .. })).count(), 1);
        let bytes: Vec<u8> = parts
            .iter()
            .filter_map(|p| if let ResponsePart::Chunk { bytes } = p { Some(bytes.as_slice()) } else { None })
            .flatten()
            .copied()
            .collect();
        assert_eq!(bytes, b"hello\0");
    }

    pub fn run() {
        let mt = MainThread::get().unwrap();
        let _app = app::application(mt).unwrap();
        register();
        let selected = std::env::args().nth(1);
        for name in ["bytes", "queued", "timeout", "head-disarms-timeout", "cancel", "close", "url-policy"] {
            if selected.as_deref().is_some_and(|selected| selected != name) {
                continue;
            }
            autoreleasepool(|| {
                let recording = Rc::new(Recording::default());
                let path = match name {
                    "timeout" => "/wait",
                    "head-disarms-timeout" => "/slow",
                    "cancel" => "/cancel",
                    "close" => "/close",
                    _ => "/fast",
                };
                let timeout = if matches!(name, "timeout" | "head-disarms-timeout") { 100 } else { 1000 };
                let mut request = request_for(1, path, timeout);
                if name == "url-policy" {
                    request.url = "http://desen.test/fast".into();
                }
                recording.requests.borrow_mut().push(Request::Http(request));
                recording.cancel_on_head.set(name == "cancel");
                let before_requests = REQUESTS.load(Ordering::Relaxed);
                let (view, window, data) = view(mt, &recording, name);
                match name {
                    "bytes" | "head-disarms-timeout" => {
                        wait(&recording, 1, true);
                        success(&responses(&recording, 1));
                        run_loop(0.05);
                        let messages = recording.messages.borrow();
                        let response =
                            messages.iter().position(|m| matches!(m.body, MessageBody::Response(_))).unwrap();
                        assert!(
                            messages[response + 1..].iter().any(|m| matches!(m.body, MessageBody::Tick)),
                            "a response wakes the ordinary Session planner"
                        );
                        assert!(messages.windows(2).all(|pair| pair[0].t <= pair[1].t));
                        assert_eq!(
                            *SENT.lock().unwrap(),
                            Some(Sent {
                                method: "POST".into(),
                                header: "bytes".into(),
                                body: b"request\0bytes".to_vec(),
                                cookies: false,
                                cache: 1
                            }),
                            "authored method/header/body and explicit no-cookies/no-cache policy reach the native task"
                        );
                    }
                    "timeout" => {
                        wait(&recording, 1, true);
                        assert_eq!(
                            responses(&recording, 1),
                            [ResponsePart::Error { reason: NetworkFailure::Timeout }]
                        );
                        run_loop(0.4);
                        assert_eq!(
                            responses(&recording, 1).len(),
                            1,
                            "late native callbacks must remain suppressed"
                        );
                    }
                    "cancel" => {
                        wait(&recording, 2, true);
                        success(&responses(&recording, 2));
                        let cancelled = responses(&recording, 1);
                        assert!(matches!(cancelled.first(), Some(ResponsePart::Head { .. })));
                        assert!(cancelled.iter().all(|part| matches!(
                            part,
                            ResponsePart::Head { .. } | ResponsePart::Chunk { .. }
                        )));
                        run_loop(0.4);
                        assert_eq!(
                            responses(&recording, 1),
                            cancelled,
                            "http-cancel has no terminal or late answer"
                        );
                    }
                    "close" => {
                        wait(&recording, 1, false);
                        let before_close = responses(&recording, 1);
                        assert!(
                            matches!(before_close.first(), Some(ResponsePart::Head { .. })),
                            "request must be active before closing"
                        );
                        assert!(before_close.iter().all(|part| matches!(
                            part,
                            ResponsePart::Head { .. } | ResponsePart::Chunk { .. }
                        )));
                        cleanup(view, window, &data);
                        assert_eq!(recording.drops.get(), 1);
                        run_loop(0.4);
                        assert_eq!(responses(&recording, 1), before_close);
                        println!("http {name}: ok");
                        return;
                    }
                    "queued" => {
                        view.with_state(|state| state.with_session(|_| run_loop(0.2)));
                        assert!(
                            responses(&recording, 1).is_empty(),
                            "native callbacks queue while the Session is borrowed"
                        );
                        view.send_input(InputKind::Back);
                        wait(&recording, 1, true);
                        success(&responses(&recording, 1));
                        let messages = recording.messages.borrow();
                        let end = messages
                            .iter()
                            .position(|m| {
                                matches!(
                                    &m.body,
                                    MessageBody::Response(Response { part: ResponsePart::End, .. })
                                )
                            })
                            .unwrap();
                        let input =
                            messages.iter().position(|m| matches!(&m.body, MessageBody::Input(_))).unwrap();
                        assert!(end < input, "queued responses stay in order before the newer input");
                    }
                    "url-policy" => {
                        wait(&recording, 1, true);
                        assert_eq!(
                            responses(&recording, 1),
                            [ResponsePart::Error { reason: NetworkFailure::Network }]
                        );
                        assert_eq!(
                            REQUESTS.load(Ordering::Relaxed),
                            before_requests,
                            "a forbidden URL is never sent"
                        );
                    }
                    _ => unreachable!(),
                }
                view.send_input(InputKind::Back);
                cleanup(view, window, &data);
                println!("http {name}: ok");
            });
        }
    }
}

#[cfg(target_os = "macos")]
fn main() {
    native::run();
}

#[cfg(not(target_os = "macos"))]
fn main() {}
