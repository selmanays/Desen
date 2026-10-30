//! Real AppKit drag sessions, begun only by the current mouseDragged callback.
use super::super::foundation::{NSArray, NSString};
use super::super::objc::{Encode, NSPoint};
use super::*;
use desen_frame::{DragEffect, DragFile, PartContent, PointerButton, PointerPhase};
use desen_shell::host::DragBitmap;
use desen_shell_native::files::GrantReader;
use std::io::{Read, Write};

pub(super) struct Offer {
    pub id: u64,
    pub input: u64,
    pub pointer: u64,
    pub effect: DragEffect,
    pub text: Option<String>,
    pub files: Vec<DragFile>,
    pub image: Option<DragBitmap>,
    pub image_required: bool,
}
#[derive(Default)]
pub(super) struct Outgoing {
    press: Option<(u64, u64)>,
    prepared: Option<Offer>,
    active: Option<Active>,
    /// One serial Foundation writer queue for this native session's promises.
    promise_writes: Option<Id<Object>>,
}
struct Active {
    id: u64,
    effect: DragEffect,
    session: Option<Id<Object>>,
    started: bool,
    ended: Option<bool>,
}
impl Outgoing {
    pub(super) fn input(&mut self, id: u64, pointer: &desen_frame::PointerInput) {
        match (pointer.kind, pointer.button) {
            (PointerPhase::Down, Some(PointerButton::Primary)) => {
                self.press = Some((id, pointer.pointer));
                self.prepared = None;
            }
            (PointerPhase::Up, Some(PointerButton::Primary)) | (PointerPhase::Cancel, _) => {
                self.press = None;
                self.prepared = None;
            }
            _ => {}
        }
    }
    pub(super) fn cancel(&mut self, id: u64) {
        if self.prepared.as_ref().is_some_and(|offer| offer.id == id) {
            self.prepared = None;
        }
        if self.active.as_ref().is_some_and(|active| active.id == id) {
            // AppKit owns an already-started session. Retire its Core callback
            // identity; a late native terminal may not end a newer claim.
            self.active = None;
        }
    }
}
fn reply(state: &ViewState, id: u64, part: DataPart) {
    state.deliver(Pending::Data(DataReply { request: id, part }));
    after_messages(state);
}
fn refused(state: &ViewState, id: u64, message: &str) {
    reply(state, id, DataPart::Error { kind: DataErrorKind::Unsupported, message: message.into() });
}
pub(super) fn prepare(state: &ViewState, offer: Offer) {
    let id = offer.id;
    let valid = {
        let outgoing = state.outgoing_drag.borrow();
        outgoing.active.is_none() && outgoing.press == Some((offer.input, offer.pointer))
    };
    if !valid || state.closing() {
        refused(state, id, "native drag offer is not the current primary press");
    } else if offer.image_required && offer.image.is_none() {
        refused(state, id, "the actual drag preview layer is unavailable");
    } else if offer.text.is_none() && offer.files.is_empty() {
        refused(state, id, "the drag has no platform-exportable data");
    } else {
        let previous = state.outgoing_drag.borrow_mut().prepared.replace(offer);
        if let Some(previous) = previous
            && previous.id != id
        {
            refused(state, previous.id, "native drag offer was superseded");
        }
    }
}

/// `event` is the live NSEvent delivered to this mouseDragged callback.
pub(super) fn start(state: &ViewState, event: Id_, position: Point) {
    let mut offer = {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        let Some(offer) = outgoing.prepared.take() else { return };
        if outgoing.press != Some((offer.input, offer.pointer)) || outgoing.active.is_some() {
            drop(outgoing);
            refused(state, offer.id, "the prepared native drag press is stale");
            return;
        }
        offer
    };
    let id = offer.id;
    let Some(density) = state
        .with_session(|session| session.frame_density())
        .filter(|density| density.is_finite() && *density > 0.0)
    else {
        refused(state, id, "the current window raster density is unavailable");
        return;
    };
    let result = items(state, &mut offer, position, density);
    let (items, keep) = match result {
        Ok(value) => value,
        Err(error) => {
            refused(state, id, &error.to_string());
            return;
        }
    };
    state.outgoing_drag.borrow_mut().active =
        Some(Active { id, effect: offer.effect, session: None, started: false, ended: None });
    // SAFETY: current view/event and actual NSPasteboardWriting drag items;
    // no Rust RefCell borrow survives this potentially reentrant AppKit call.
    let session: Id_ = unsafe {
        send(
            state.view,
            sel!(c"beginDraggingSessionWithItems:event:source:"),
            (items.as_object(), event, state.view),
        )
    };
    // SAFETY: beginDraggingSession returns a live +0 session or nil.
    let session = unsafe { Id::<Object>::retain(session) };
    let Some(session) = session else {
        state.outgoing_drag.borrow_mut().active = None;
        refused(state, id, "AppKit did not begin a dragging session");
        return;
    };
    // Keep the single real preview at its declared point; AppKit's default
    // multi-item pile must not duplicate/reposition the composited source.
    // SAFETY: NSDraggingFormationNone is NSInteger 1 in NSDragging.h.
    unsafe {
        send::<_, ()>(session.as_object(), sel!(c"setDraggingFormation:"), (1isize,));
    }
    // Items retain their provider; provider.userInfo retains its real source
    // delegate until promised file transfer ends, including after drag-ended.
    drop(keep);
    let ended = {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        let Some(active) = outgoing.active.as_mut().filter(|active| active.id == id) else { return };
        active.session = Some(session);
        active.started = true;
        active.ended.take()
    };
    reply(state, id, DataPart::Update { value: ReplyValue::Bool(true) });
    if let Some(accepted) = ended {
        finish(state, id, accepted);
    }
}
fn finish(state: &ViewState, id: u64, accepted: bool) {
    {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        if outgoing.active.as_ref().is_none_or(|active| active.id != id) {
            return;
        }
        outgoing.active = None;
        outgoing.press = None;
    }
    {
        reply(state, id, DataPart::End { value: ReplyValue::Bool(accepted) });
        // AppKit owns physical release during its drag. Retire the same native
        // press tracker only after the actual terminal reached the Core ledger.
        let cancel = state.pointer.borrow_mut().resign_key();
        if let Some(pointer) = cancel {
            state.deliver(Pending::Input(InputKind::Pointer(pointer)));
        }
        after_messages(state);
    }
}
pub(super) extern "C" fn mask(this: Id_, _: Sel, _: Id_, _: isize) -> usize {
    let Some(state) = state_of(this) else { return 0 };
    state.outgoing_drag.borrow().active.as_ref().map_or(0, |active| match active.effect {
        DragEffect::Copy => 1,
        DragEffect::Link => 2,
        DragEffect::Move => 16,
    })
}
pub(super) extern "C" fn ignore_modifiers(_: Id_, _: Sel, _: Id_) -> BOOL {
    YES
}
pub(super) extern "C" fn ended(this: Id_, _: Sel, session: Id_, _: NSPoint, operation: usize) {
    let Some(state) = state_of(this) else { return };
    let terminal = {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        let Some(active) = outgoing.active.as_mut() else { return };
        if active.session.as_ref().is_some_and(|live| live.as_object() != session) {
            return;
        }
        let accepted = operation
            & match active.effect {
                DragEffect::Copy => 1,
                DragEffect::Link => 2,
                DragEffect::Move => 16,
            }
            != 0;
        if !active.started {
            active.ended = Some(accepted);
            None
        } else {
            Some((active.id, accepted))
        }
    };
    if let Some((id, accepted)) = terminal {
        finish(state, id, accepted);
    }
}

fn item(writer: Id_, rect: NSRect, image: Id_) -> Result<Id<Object>, Error> {
    let class = ClassRef::get(c"NSDraggingItem")?;
    // SAFETY: writer implements NSPasteboardWriting; frame and image use the
    // current view's flipped point coordinates, image may be nil when hidden.
    unsafe {
        let raw: Id_ = send(class.as_object(), sel!(c"alloc"), ());
        let raw: Id_ = send(raw, sel!(c"initWithPasteboardWriter:"), (writer,));
        let item = Id::<Object>::from_owned(raw).ok_or(Error::Nil("NSDraggingItem"))?;
        send::<_, ()>(item.as_object(), sel!(c"setDraggingFrame:contents:"), (rect, image));
        Ok(item)
    }
}
fn items(
    state: &ViewState,
    offer: &mut Offer,
    point: Point,
    density: f64,
) -> Result<(Id<NSArray>, Vec<Id<Object>>), Error> {
    let mut keep = Vec::new();
    let (image, rect) = if let Some(image) = &offer.image {
        let bitmap = &image.bitmap;
        let length = (bitmap.width as usize)
            .checked_mul(bitmap.height as usize)
            .and_then(|pixels| pixels.checked_mul(4));
        if length != Some(bitmap.pixels.len()) {
            return Err(Error::Unavailable("valid drag bitmap"));
        }
        let cg = quartz::cg_image_of(&bitmap.pixels, bitmap.width as usize, bitmap.height as usize)?;
        let size =
            NSSize { width: f64::from(bitmap.width) / density, height: f64::from(bitmap.height) / density };
        let class = ClassRef::get(c"NSImage")?;
        // SAFETY: NSImage retains the actual CGImage; no generated replacement.
        let image = unsafe {
            let raw: Id_ = send(class.as_object(), sel!(c"alloc"), ());
            let raw: Id_ =
                send(raw, sel!(c"initWithCGImage:size:"), (cg.as_ptr().cast_mut().cast::<Object>(), size));
            Id::<Object>::from_owned(raw).ok_or(Error::Nil("drag NSImage"))?
        };
        let rect = NSRect::new(
            f64::from(point.x) - f64::from(image_hotspot(offer)?.x) / density,
            f64::from(point.y) - f64::from(image_hotspot(offer)?.y) / density,
            size.width,
            size.height,
        );
        (Some(image), rect)
    } else {
        (None, NSRect::new(f64::from(point.x), f64::from(point.y), 0.0, 0.0))
    };
    let contents = image.as_ref().map_or(nil(), |object| object.as_object());
    if let Some(text) = &offer.text {
        let text = NSString::new(text)?;
        keep.push(item(text.as_object(), rect, contents)?);
    }
    for file in offer.files.drain(..) {
        // Move supplied bytes into the promise owner. File references instead
        // retain the exact real host grant, never a path chosen by the source.
        let DragFile { name, mime_type, size, source } = file;
        let reader = match source {
            PartContent::Bytes(bytes) if bytes.len() as u64 == size => GrantReader::from_bytes(bytes),
            PartContent::File(file)
                if file.name == name && file.mime_type == mime_type && file.size == size =>
            {
                state.files.borrow().reader(&file).map_err(|_| Error::Unavailable("granted drag file"))?
            }
            _ => return Err(Error::Unavailable("complete matching drag file custody")),
        };
        let queue = promise_write_queue(state)?;
        let provider = promise(&name, size, reader, queue)?;
        let first = keep.is_empty();
        let frame = if first { rect } else { NSRect::new(rect.origin.x, rect.origin.y, 0.0, 0.0) };
        keep.push(item(provider.as_object(), frame, if first { contents } else { nil() })?);
    }
    if keep.is_empty() {
        return Err(Error::Unavailable("drag pasteboard data"));
    }
    let array = NSArray::of(&keep.iter().map(|object| object.as_object()).collect::<Vec<_>>())?;
    Ok((array, keep))
}
fn image_hotspot(offer: &Offer) -> Result<Point, Error> {
    offer
        .image
        .as_ref()
        .map(|image| image.hotspot)
        .filter(|point| point.x.is_finite() && point.y.is_finite())
        .ok_or(Error::Unavailable("actual drag hotspot"))
}

const PROMISE_IVAR: &CStr = c"desenDragPromise";
static PROMISE_CLASS: OnceLock<Result<(ClassRef, isize), Error>> = OnceLock::new();
struct Promise {
    name: Id<NSString>,
    reader: GrantReader,
    size: u64,
    queue: Id<Object>,
}
fn promise_write_queue(state: &ViewState) -> Result<Id<Object>, Error> {
    if let Some(queue) = state.outgoing_drag.borrow().promise_writes.clone() {
        return Ok(queue);
    }
    // SAFETY: Foundation's NSOperationQueue has designated plain init. This
    // creation runs on the native event thread, outside any state borrow.
    let queue: Id<Object> = unsafe { super::super::foundation::new_object(c"NSOperationQueue")? };
    // SAFETY: NSInteger1 serializes real provider writes on this one queue;
    // the callbacks read only immutable grant custody and receiver URLs.
    unsafe { send::<_, ()>(queue.as_object(), sel!(c"setMaxConcurrentOperationCount:"), (1isize,)) };
    state.outgoing_drag.borrow_mut().promise_writes = Some(queue.clone());
    Ok(queue)
}
pub(super) fn ensure_promise_protocol() -> Result<(), Error> {
    // SAFETY: owner-built C getter returns the actual installed SDK @protocol
    // object with image lifetime, just as the existing HTTP delegate bridge.
    let protocol = unsafe { super::super::ffi::desen_file_promise_provider_protocol() };
    if protocol.is_null() {
        return Err(Error::MissingProtocol(c"NSFilePromiseProviderDelegate"));
    }
    Ok(())
}
pub(super) fn promise_methods() -> Vec<Method> {
    vec![
        method(
            c"filePromiseProvider:fileNameForType:",
            promise_name as extern "C" fn(Id_, Sel, Id_, Id_) -> Id_,
        ),
        method(
            c"filePromiseProvider:writePromiseToURL:completionHandler:",
            promise_write as extern "C" fn(Id_, Sel, Id_, Id_, Completion),
        ),
        method(
            c"operationQueueForFilePromiseProvider:",
            promise_operation_queue as extern "C" fn(Id_, Sel, Id_) -> Id_,
        ),
        method(c"dealloc", promise_dealloc as extern "C" fn(Id_, Sel)),
    ]
}
fn promise_class() -> Result<(ClassRef, isize), Error> {
    PROMISE_CLASS
        .get_or_init(|| {
            ensure_promise_protocol()?;
            let mut class = ClassBuilder::new(c"DesenDragFilePromise", ClassRef::get(c"NSObject")?)?;
            class.add_ivar::<*mut c_void>(PROMISE_IVAR)?;
            class.add_protocol(c"NSFilePromiseProviderDelegate")?;
            for method in promise_methods() {
                // SAFETY: actual typed delegate IMPs; the native platform test
                // checks this same list against AppKit's protocol declarations.
                unsafe { class.add_method(&method)? };
            }
            let class = class.register();
            Ok((class, ivar_offset(class, PROMISE_IVAR)?))
        })
        .clone()
}
fn promise(name: &str, size: u64, reader: GrantReader, queue: Id<Object>) -> Result<Id<Object>, Error> {
    if name.is_empty() || std::path::Path::new(name).file_name().and_then(|n| n.to_str()) != Some(name) {
        return Err(Error::Unavailable("base drag filename"));
    }
    let (class, offset) = promise_class()?;
    let name = NSString::new(name)?;
    // SAFETY: registered NSObject subclass has plain init and pointer ivar.
    let delegate = unsafe {
        let raw: Id_ = send(class.as_object(), sel!(c"new"), ());
        let delegate = Id::<Object>::from_owned(raw).ok_or(Error::Nil("file promise delegate"))?;
        delegate
            .as_object()
            .cast::<u8>()
            .offset(offset)
            .cast::<*mut Promise>()
            .write(Box::into_raw(Box::new(Promise { name, reader, size, queue })));
        delegate
    };
    let kind = NSString::new("public.data")?;
    let class = ClassRef::get(c"NSFilePromiseProvider")?;
    // SAFETY: public.data conforms to the installed API's data requirement;
    // userInfo strongly owns the weak delegate for actual promise lifetime.
    unsafe {
        let raw: Id_ = send(class.as_object(), sel!(c"alloc"), ());
        let raw: Id_ =
            send(raw, sel!(c"initWithFileType:delegate:"), (kind.as_object(), delegate.as_object()));
        let provider = Id::<Object>::from_owned(raw).ok_or(Error::Nil("NSFilePromiseProvider"))?;
        send::<_, ()>(provider.as_object(), sel!(c"setUserInfo:"), (delegate.as_object(),));
        Ok(provider)
    }
}
fn promise_of<'a>(this: Id_) -> Option<&'a Promise> {
    let Ok((_, offset)) = promise_class() else { return None };
    // SAFETY: registered live promise owns the pointer until dealloc.
    unsafe { this.cast::<u8>().offset(offset).cast::<*mut Promise>().read().as_ref() }
}
extern "C" fn promise_name(this: Id_, _: Sel, _: Id_, _: Id_) -> Id_ {
    promise_of(this).map_or(nil(), |promise| promise.name.as_object())
}
extern "C" fn promise_operation_queue(this: Id_, _: Sel, _: Id_) -> Id_ {
    promise_of(this).map_or(nil(), |promise| promise.queue.as_object())
}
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
// SAFETY: NSFilePromiseProvider's completion argument is the native @? block.
unsafe impl Encode for Completion {
    const ENCODING: &'static str = "@?";
}
extern "C" fn promise_write(this: Id_, _: Sel, _: Id_, url: Id_, completion: Completion) {
    let result = (|| -> std::io::Result<()> {
        let (mut reader, size) = {
            let promise = promise_of(this).ok_or_else(|| std::io::Error::other("file promise retired"))?;
            (promise.reader.clone(), promise.size)
        };
        // No ViewState, Driver, UIKit/AppKit object or RefCell borrow crosses
        // this background I/O; the immutable grant has its own actual owner.
        // SAFETY: native promise supplies the actual receiver-selected NSURL;
        // fileSystemRepresentation is NUL-terminated for that URL's lifetime.
        let path: *const std::ffi::c_char = unsafe { send(url, sel!(c"fileSystemRepresentation"), ()) };
        if path.is_null() {
            return Err(std::io::Error::other("missing promise destination"));
        }
        use std::os::unix::ffi::OsStrExt;
        // SAFETY: live NSURL owns the returned C path throughout callback.
        let bytes = unsafe { CStr::from_ptr(path).to_bytes() };
        let path = std::path::Path::new(std::ffi::OsStr::from_bytes(bytes));
        let mut output = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
        let result = (|| {
            let limit = size.checked_add(1).ok_or_else(|| std::io::Error::other("file length overflow"))?;
            let copied = std::io::copy(&mut reader.by_ref().take(limit), &mut output)?;
            if copied != size {
                return Err(std::io::Error::other("granted file size changed"));
            }
            output.flush()?;
            output.sync_all()
        })();
        drop(output);
        if result.is_err() {
            let _ = std::fs::remove_file(path);
        }
        result
    })();
    let error = if result.is_err() {
        ClassRef::get(c"NSError").ok().and_then(|class| {
            NSString::new("NSCocoaErrorDomain").ok().and_then(|domain| {
                // SAFETY: NSError factory returns a live autoreleased error.
                let raw: Id_ = unsafe {
                    send(
                        class.as_object(),
                        sel!(c"errorWithDomain:code:userInfo:"),
                        (domain.as_object(), 512isize, nil()),
                    )
                };
                // SAFETY: returned pointer is live or nil.
                unsafe { Id::<Object>::retain(raw) }
            })
        })
    } else {
        None
    };
    if let Err(reason) = result {
        report(&format!("native drag file promise failed: {reason}"));
    }
    if !completion.0.is_null() {
        // SAFETY: installed delegate ABI is void (^)(NSError*); callback's
        // block remains live here and is invoked once, synchronously.
        unsafe {
            let block = completion.0.cast::<Block<extern "C" fn(*const c_void, Id_)>>();
            ((*block).invoke)(completion.0, error.as_ref().map_or(nil(), |object| object.as_object()));
        }
    }
}
extern "C" fn promise_dealloc(this: Id_, _: Sel) {
    if let Some(Ok((_, offset))) = PROMISE_CLASS.get() {
        // SAFETY: final NSObject callback owns the unique Rust state pointer.
        unsafe {
            let slot = this.cast::<u8>().offset(*offset).cast::<*mut Promise>();
            let pointer = slot.read();
            slot.write(std::ptr::null_mut());
            if !pointer.is_null() {
                drop(Box::from_raw(pointer));
            }
        }
    }
    if let Ok(class) = ClassRef::get(c"NSObject") {
        // SAFETY: direct superclass dealloc, no later Rust state access.
        unsafe {
            send_super::<_, ()>(this, class, sel!(c"dealloc"), ());
        }
    }
}
