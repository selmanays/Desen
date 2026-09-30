//! Actual native file requests through View + Session. Test-only panel
//! callbacks choose fixture paths; NSURLProtocol supplies bytes without a network.
//! Every assertion uses APIs already present on the base commit.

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
        DataPart, Frame, InputKind, LoadResult, Message, MessageBody, ReplyValue, Request, TickOutput,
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
                header: NSString::retained(header).map(|s| s.to_string_lossy()).unwrap_or_default(),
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
            let length_name = NSString::new("Content-Length").unwrap();
            let length_value = NSString::new("6").unwrap();
            let mut names = vec![header_name.as_object(), mime_name.as_object(), length_name.as_object()];
            let mut values = vec![header_value.as_object(), mime_value.as_object(), length_value.as_object()];
            let encoding_name = NSString::new("Content-Encoding").unwrap();
            let encoding_value = NSString::new("gzip").unwrap();
            if path(this) == "/decoded" {
                names.push(encoding_name.as_object());
                values.push(encoding_value.as_object());
            }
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
        cancel_on_progress: Cell<bool>,
        cancel_on_back: Cell<bool>,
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
                MessageBody::Data(data)
                    if matches!(data.part, DataPart::Update { .. })
                        && self.0.cancel_on_progress.replace(false) =>
                {
                    self.0.requests.borrow_mut().push(Request::RequestCancel { id: data.request });
                    Reply::None
                }
                MessageBody::Input(input)
                    if matches!(input.kind, InputKind::Back) && self.0.cancel_on_back.replace(false) =>
                {
                    self.0.requests.borrow_mut().push(Request::RequestCancel { id: 1 });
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

    fn parts(recording: &Recording, id: u64) -> Vec<DataPart> {
        recording
            .messages
            .borrow()
            .iter()
            .filter_map(|m| match &m.body {
                MessageBody::Data(data) if data.request == id => Some(data.part.clone()),
                _ => None,
            })
            .collect()
    }

    fn wait(recording: &Recording, id: u64, terminal: bool) {
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until {
            let parts = parts(recording, id);
            if if terminal {
                parts
                    .iter()
                    .any(|p| matches!(p, DataPart::End { .. } | DataPart::Error { .. } | DataPart::Cancelled))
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
            "File request test",
        )
        .unwrap();
        view.attach(&window).unwrap();
        MODAL_VIEW.store(view.as_object(), Ordering::Relaxed);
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
        MODAL_VIEW.store(std::ptr::null_mut(), Ordering::Relaxed);
        // SAFETY: this live view implements the ordinary window-close callback.
        unsafe {
            send::<_, ()>(view.as_object(), sel(c"windowWillClose:"), (std::ptr::null_mut::<Object>(),))
        };
        window.remove_content_view();
        drop(view);
        drop(window);
        let _ = std::fs::remove_dir_all(data);
    }

    static MODAL_VIEW: AtomicPtr<Object> = AtomicPtr::new(std::ptr::null_mut());
    static MODAL_ACTION: AtomicUsize = AtomicUsize::new(0);
    static PANEL_CANCELS: AtomicUsize = AtomicUsize::new(0);
    static SELECTED: Mutex<Option<std::path::PathBuf>> = Mutex::new(None);
    static CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static CHOSEN_NAME: Mutex<Option<String>> = Mutex::new(None);
    static MULTIPLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static FILTERED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    extern "C" fn modal(this: *mut Object, _sel: Sel) -> isize {
        *CHOSEN_NAME.lock().unwrap() = property(this, c"nameFieldStringValue");
        // SAFETY: the subclass test protects the NSOpenPanel-only property.
        if unsafe {
            send::<_, BOOL>(
                this,
                sel(c"isKindOfClass:"),
                (ClassRef::get(c"NSOpenPanel").unwrap().as_object(),),
            )
        } != ffi::NO
        {
            MULTIPLE.store(
                unsafe { send::<_, BOOL>(this, sel(c"allowsMultipleSelection"), ()) } != ffi::NO,
                Ordering::Relaxed,
            );
            // SAFETY: the panel's live delegate implements its documented filter.
            let allowed = unsafe {
                let delegate: *mut Object = send(this, sel(c"delegate"), ());
                let good = selected(this, sel(c"URL"));
                let bad_path = SELECTED.lock().unwrap().as_ref().unwrap().with_extension("txt");
                let text = NSString::new(bad_path.to_str().unwrap()).unwrap();
                let bad: *mut Object = send(
                    ClassRef::get(c"NSURL").unwrap().as_object(),
                    sel(c"fileURLWithPath:"),
                    (text.as_object(),),
                );
                send::<_, BOOL>(delegate, sel(c"panel:shouldEnableURL:"), (this, good)) != ffi::NO
                    && send::<_, BOOL>(delegate, sel(c"panel:shouldEnableURL:"), (this, bad)) == ffi::NO
            };
            FILTERED.store(allowed, Ordering::Relaxed);
        }
        let action = MODAL_ACTION.swap(0, Ordering::Relaxed);
        if action != 0 {
            // SAFETY: launch holds this view live while its panel callback runs.
            let view = unsafe { Id::<DesenView>::retain(MODAL_VIEW.load(Ordering::Relaxed).cast()) }.unwrap();
            if action == 1 {
                // The fixture window is actually hidden; its ordinary callback
                // moves the input-driven tick to the nested timer run loop.
                unsafe {
                    send::<_, ()>(
                        view.as_object(),
                        sel(c"windowDidChangeOcclusionState:"),
                        (std::ptr::null_mut::<Object>(),),
                    );
                }
                view.send_input(InputKind::Back);
                // A nested main loop delivers the ordinary cancellation tick.
                run_loop(0.03);
            } else {
                unsafe {
                    send::<_, ()>(
                        view.as_object(),
                        sel(c"windowWillClose:"),
                        (std::ptr::null_mut::<Object>(),),
                    )
                };
            }
        }
        // Deliberately return a late accepted selection even after cancel/close.
        if CANCEL.load(Ordering::Relaxed) { 0 } else { 1 }
    }

    extern "C" fn cancel_panel(_this: *mut Object, _sel: Sel, _sender: *mut Object) {
        PANEL_CANCELS.fetch_add(1, Ordering::Relaxed);
    }

    extern "C" fn selected(_this: *mut Object, _sel: Sel) -> *mut Object {
        let path = SELECTED.lock().unwrap().as_ref().unwrap().to_str().unwrap().to_owned();
        let path = NSString::new(&path).unwrap();
        // SAFETY: NSURL copies the path into an autoreleased URL in the current pool.
        unsafe {
            send(ClassRef::get(c"NSURL").unwrap().as_object(), sel(c"fileURLWithPath:"), (path.as_object(),))
        }
    }

    extern "C" fn selected_urls(this: *mut Object, command: Sel) -> *mut Object {
        let url = selected(this, command);
        // SAFETY: +arrayWithObject retains the live URL in its autoreleased array.
        unsafe { send(ClassRef::get(c"NSArray").unwrap().as_object(), sel(c"arrayWithObject:"), (url,)) }
    }

    fn panel_fixture() {
        for (class, replacement) in [
            (c"NSSavePanel", method(c"runModal", modal as extern "C" fn(*mut Object, Sel) -> isize)),
            (
                c"NSSavePanel",
                method(c"cancel:", cancel_panel as extern "C" fn(*mut Object, Sel, *mut Object)),
            ),
            (c"NSSavePanel", method(c"URL", selected as extern "C" fn(*mut Object, Sel) -> *mut Object)),
            (
                c"NSOpenPanel",
                method(c"URLs", selected_urls as extern "C" fn(*mut Object, Sel) -> *mut Object),
            ),
        ] {
            // SAFETY: these exact test-process panel IMP signatures replace only
            // chooser results; product transport, filesystem and Session remain real.
            unsafe {
                let existing = ffi::class_getInstanceMethod(
                    ClassRef::get(class).unwrap().as_ptr(),
                    ffi::sel_registerName(replacement.sel.as_ptr()),
                );
                assert!(!existing.is_null());
                method_setImplementation(existing.cast_mut(), replacement.imp);
            }
        }
    }

    pub fn run() {
        let mt = MainThread::get().unwrap();
        let _app = app::application(mt).unwrap();
        register();
        panel_fixture();
        let only = std::env::args().nth(1);
        for name in [
            "content",
            "chooser-cancel",
            "open-metadata",
            "download",
            "decoded-download",
            "cancel-download",
            "close-download",
            "write-error",
            "cancel-save-picker",
            "cancel-open-picker",
            "close-picker",
        ] {
            if only.as_deref().is_some_and(|only| only != name) {
                continue;
            }
            autoreleasepool(|| {
                let target_dir =
                    std::env::temp_dir().join(format!("desen-files-{}-{name}", std::process::id()));
                std::fs::create_dir_all(&target_dir).unwrap();
                let target =
                    target_dir.join(if name == "write-error" { "missing/notes.dsn" } else { "notes.dsn" });
                if name != "write-error" {
                    std::fs::write(&target, b"previous").unwrap();
                }
                *SELECTED.lock().unwrap() = Some(target.clone());
                CANCEL.store(name == "chooser-cancel", Ordering::Relaxed);
                PANEL_CANCELS.store(0, Ordering::Relaxed);
                MODAL_ACTION.store(
                    match name {
                        "cancel-save-picker" | "cancel-open-picker" => 1,
                        "close-picker" => 2,
                        _ => 0,
                    },
                    Ordering::Relaxed,
                );
                let recording = Rc::new(Recording::default());
                recording.cancel_on_back.set(name.starts_with("cancel-") && name.ends_with("picker"));
                let download =
                    matches!(name, "download" | "decoded-download" | "cancel-download" | "close-download");
                recording.cancel_on_progress.set(name == "cancel-download");
                recording.requests.borrow_mut().push(
                    if matches!(name, "open-metadata" | "cancel-open-picker") {
                        Request::FileOpen { id: 1, multiple: true, accept: vec![".dsn".into()] }
                    } else {
                        Request::FileSave {
                            id: 1,
                            name: "Türkçe.dsn".into(),
                            content: (!download).then(|| "Türkçe\0".as_bytes().to_vec()),
                            url: download.then(|| {
                                format!(
                                    "https://desen.test/{}",
                                    if name == "decoded-download" {
                                        "decoded"
                                    } else if name == "download" {
                                        "fast"
                                    } else {
                                        "slow"
                                    }
                                )
                            }),
                        }
                    },
                );
                let (view, window, data) = view(mt, &recording, name);
                match name {
                    "cancel-save-picker" | "cancel-open-picker" | "close-picker" => {
                        assert_eq!(
                            PANEL_CANCELS.load(Ordering::Relaxed),
                            1,
                            "the actual pending chooser receives cancel after registry borrow ends"
                        );
                        assert_eq!(
                            std::fs::read(&target).unwrap(),
                            b"previous",
                            "late accepted selection cannot resume a cancelled job"
                        );
                        assert!(
                            parts(&recording, 1).is_empty(),
                            "late chooser callback cannot reach the core"
                        );
                        if name == "close-picker" {
                            assert_eq!(recording.drops.get(), 1, "nested close drops the session");
                        }
                    }
                    "content" => {
                        wait(&recording, 1, true);
                        assert_eq!(
                            std::fs::read(&target).unwrap(),
                            "Türkçe\0".as_bytes(),
                            "actual chosen file must receive UTF-8 bytes"
                        );
                        assert_eq!(parts(&recording, 1), [DataPart::End { value: ReplyValue::None }]);
                        assert_eq!(CHOSEN_NAME.lock().unwrap().as_deref(), Some("Türkçe.dsn"));
                    }
                    "chooser-cancel" => {
                        wait(&recording, 1, true);
                        assert_eq!(parts(&recording, 1), [DataPart::Cancelled]);
                        assert_eq!(std::fs::read(&target).unwrap(), b"previous");
                    }
                    "open-metadata" => {
                        wait(&recording, 1, true);
                        let got = parts(&recording, 1);
                        let [DataPart::End { value: ReplyValue::List(files) }] = got.as_slice() else {
                            panic!("actual chooser files: {got:?}")
                        };
                        let [ReplyValue::File(file)] = files.as_slice() else { panic!() };
                        assert_eq!(
                            (file.name.as_str(), file.size, file.bytes.as_deref()),
                            ("notes.dsn", 8, Some(b"previous".as_slice()))
                        );
                        assert!(file.reference > 0);
                        assert!(MULTIPLE.load(Ordering::Relaxed));
                        assert!(
                            FILTERED.load(Ordering::Relaxed),
                            "authored extension acceptance reaches the actual panel delegate"
                        );
                    }
                    "decoded-download" => {
                        wait(&recording, 1, true);
                        assert_eq!(std::fs::read(&target).unwrap(), b"hello\0");
                        assert_eq!(
                            parts(&recording, 1),
                            [DataPart::End { value: ReplyValue::None }],
                            "encoded Content-Length cannot measure decoded bytes"
                        );
                    }
                    "download" => {
                        wait(&recording, 1, true);
                        assert_eq!(std::fs::read(&target).unwrap(), b"hello\0");
                        let got = parts(&recording, 1);
                        assert_eq!(got.last(), Some(&DataPart::End { value: ReplyValue::None }));
                        assert!(got.iter().any(|p| matches!(p, DataPart::Update { value: ReplyValue::Record(fields) } if fields.iter().any(|(k,v)| k == "progress" && matches!(v, ReplyValue::Number(n) if *n > 0.0 && *n <= 1.0)))));
                        let sent = SENT.lock().unwrap();
                        let sent = sent.as_ref().unwrap();
                        assert_eq!(
                            (sent.method.as_str(), sent.cookies, sent.body.as_slice()),
                            ("GET", false, [].as_slice())
                        );
                    }
                    "cancel-download" => {
                        wait(&recording, 1, false);
                        run_loop(0.4);
                        let got = parts(&recording, 1);
                        assert!(!got.is_empty(), "actual observed progress preceded cancellation");
                        assert!(
                            got.iter().all(|p| matches!(p, DataPart::Update { .. })),
                            "late terminal callbacks suppressed: {got:?}"
                        );
                        assert_eq!(std::fs::read(&target).unwrap(), b"previous");
                    }
                    "close-download" => {
                        wait(&recording, 1, false);
                        assert!(!parts(&recording, 1).is_empty(), "actual download starts before close");
                        let before = parts(&recording, 1);
                        cleanup(view, window, &data);
                        run_loop(0.4);
                        assert_eq!(parts(&recording, 1), before);
                        assert_eq!(std::fs::read(&target).unwrap(), b"previous");
                        assert_eq!(
                            std::fs::read_dir(&target_dir).unwrap().count(),
                            1,
                            "partial file removed"
                        );
                        std::fs::remove_dir_all(target_dir).unwrap();
                        println!("file {name}: ok");
                        return;
                    }
                    "write-error" => {
                        wait(&recording, 1, true);
                        assert!(matches!(
                            parts(&recording, 1).as_slice(),
                            [DataPart::Error { kind: desen_frame::DataErrorKind::Network, .. }]
                        ));
                        assert!(!target.exists());
                    }
                    _ => unreachable!(),
                }
                cleanup(view, window, &data);
                assert_eq!(
                    std::fs::read_dir(&target_dir).unwrap().count(),
                    usize::from(name != "write-error"),
                    "no partial file remains"
                );
                std::fs::remove_dir_all(target_dir).unwrap();
                println!("file {name}: ok");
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
