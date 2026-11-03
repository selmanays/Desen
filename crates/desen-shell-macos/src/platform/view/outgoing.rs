//! Real AppKit drag sessions use the matching genuine mouseDown at mouseDragged handoff.
use super::super::foundation::{NSArray, NSString};
use super::super::objc::{Encode, NSPoint};
use super::*;
use desen_frame::{DragEffect, DragFile, PartContent, PointerButton, PointerPhase};
use desen_shell::host::DragBitmap;
use desen_shell_native::files::GrantReader;
use std::io::{Read, Write};
use std::rc::Rc;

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
    down_generation: u64,
    // A source/load lifetime token, owned only by this platform view.
    epoch: Rc<()>,
    native_down: Option<NativeDown>,
    prepared: Option<Offer>,
    refreshing: Option<(u64, u64, u64)>,
    refused_refresh: Option<(u64, u64, u64)>,
    active: Option<Active>,
    /// One serial Foundation writer queue for this native session's promises.
    promise_writes: Option<Id<Object>>,
}
struct NativeDown {
    input: u64,
    pointer: u64,
    epoch: Rc<()>,
    event: Id<NSEvent>,
    position: Point,
}
#[derive(Clone, Copy)]
enum Notice {
    Began,
    Ended(usize),
}
struct Active {
    // These are only observed native facts until the returned session matches.
    pending: Vec<(Id<Object>, Notice)>,
    epoch: Rc<()>,
    // AppKit's real initiating event stays owned until terminal/cancel/close.
    _down: Id<NSEvent>,
    id: u64,
    effect: DragEffect,
    session: Option<Id<Object>>,
    started: bool,
}
impl Outgoing {
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }
    pub(super) fn input(&mut self, id: u64, pointer: &desen_frame::PointerInput) {
        match (pointer.kind, pointer.button) {
            (PointerPhase::Down, Some(PointerButton::Primary)) => {
                self.down_generation = self.down_generation.wrapping_add(1);
                self.press = Some((id, pointer.pointer));
                self.native_down = None;
                self.prepared = None;
                self.refreshing = None;
                self.refused_refresh = None;
            }
            (PointerPhase::Up, Some(PointerButton::Primary)) | (PointerPhase::Cancel, _) => {
                self.press = None;
                self.native_down = None;
                self.refreshing = None;
                self.prepared = None;
            }
            _ => {}
        }
    }
    pub(super) fn cancel(&mut self, id: u64) {
        if self.prepared.as_ref().is_some_and(|offer| offer.id == id)
            || self.active.as_ref().is_some_and(|active| active.id == id)
            || self.refreshing.is_some_and(|key| key.0 == id)
        {
            self.native_down = None;
        }
        if let Some(key) = self.refreshing.filter(|key| key.0 == id) {
            self.refused_refresh = Some(key);
            self.refreshing = None;
        }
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
/// Associates a genuine AppKit Down only with its synchronously observed
/// normal Driver receipt. Busy/deferred inputs still run locally; their
/// native event is never guessed onto a later delivery.
pub(super) fn deliver_pointer(
    state: &ViewState,
    event: &NSEvent,
    input: desen_frame::PointerInput,
    position: Point,
) {
    // NSEventTypeLeftMouseDown=1 in the installed AppKit NSEvent.h.
    let primary_down = input.kind == PointerPhase::Down
        && input.button == Some(PointerButton::Primary)
        && event.event_type() == 1;
    let binding = if primary_down {
        state.outgoing_drag.borrow_mut().native_down = None;
        // Drain older receipts before recording this one; Pending remains
        // platform-independent and carries no Objective-C object.
        state.drain();
        if state.with_session(|session| session.launched()) == Some(true) {
            let outgoing = state.outgoing_drag.borrow();
            Some((outgoing.epoch.clone(), outgoing.press, outgoing.down_generation))
        } else {
            None
        }
    } else {
        None
    };
    let pointer = input.pointer;
    state.deliver(Pending::Input(InputKind::Pointer(input)));
    let Some((epoch, previous, generation)) = binding else { return };
    let receipt = {
        let outgoing = state.outgoing_drag.borrow();
        outgoing.press.filter(|press| {
            Some(*press) != previous
                && press.1 == pointer
                && outgoing.down_generation == generation.wrapping_add(1)
                && Rc::ptr_eq(&outgoing.epoch, &epoch)
        })
    };
    let Some((input, pointer)) = receipt else { return };
    // SAFETY: this is the actual live NSEvent received by mouseDown, retained
    // only after the same ordinary queued input received its real Driver id.
    let Some(event) = (unsafe { Id::<NSEvent>::retain(std::ptr::from_ref(event).cast_mut()) }) else {
        return;
    };
    let mut outgoing = state.outgoing_drag.borrow_mut();
    if !state.closing()
        && outgoing.press == Some((input, pointer))
        && outgoing.down_generation == generation.wrapping_add(1)
        && Rc::ptr_eq(&outgoing.epoch, &epoch)
    {
        outgoing.native_down = Some(NativeDown { input, pointer, epoch, event, position });
    }
}

fn reply(state: &ViewState, id: u64, part: DataPart) {
    state.deliver(Pending::Data(DataReply { request: id, part }));
    after_messages(state);
}
fn refused(state: &ViewState, id: u64, message: &str) {
    {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        if let Some(key) = outgoing.refreshing.filter(|key| key.0 == id) {
            if outgoing.refused_refresh == Some(key) {
                return;
            }
            outgoing.refused_refresh = Some(key);
        }
    }
    reply(state, id, DataPart::Error { kind: DataErrorKind::Unsupported, message: message.into() });
}
pub(super) fn prepare(state: &ViewState, offer: Offer) {
    let id = offer.id;
    if state.outgoing_drag.borrow().refused_refresh == Some((id, offer.input, offer.pointer)) {
        return;
    }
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

/// Uses only the replacement captured by this same native callback's tick.
fn refreshed_offer(state: &ViewState, offer: Offer) -> Option<Offer> {
    let key = (offer.id, offer.input, offer.pointer);
    {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        if outgoing.refreshing.is_some() {
            return None;
        }
        outgoing.refreshing = Some(key);
        outgoing.refused_refresh = None;
    }
    // Release the old captured bitmap before any reentrant engine/platform work.
    drop(offer);
    reply(state, key.0, DataPart::Update { value: ReplyValue::Bool(false) });
    tick_now(state);
    let (fresh, current, already_refused) = {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        let current = outgoing.refreshing == Some(key)
            && outgoing.press == Some((key.1, key.2))
            && outgoing.active.is_none();
        let fresh = if current
            && outgoing.refused_refresh != Some(key)
            && outgoing.prepared.as_ref().is_some_and(|offer| (offer.id, offer.input, offer.pointer) == key)
        {
            outgoing.prepared.take()
        } else {
            None
        };
        (fresh, current, outgoing.refused_refresh == Some(key))
    };
    if current
        && !state.closing()
        && let Some(fresh) = fresh
    {
        state.outgoing_drag.borrow_mut().refreshing = None;
        return Some(fresh);
    }
    if current && !state.closing() && !already_refused {
        refused(state, key.0, "the current drag preview did not refresh synchronously");
    }
    let mut outgoing = state.outgoing_drag.borrow_mut();
    if outgoing.refreshing == Some(key) {
        outgoing.refused_refresh = Some(key);
        outgoing.refreshing = None;
    }
    None
}

/// The real dragged callback triggers handoff; AppKit receives its matching
/// retained mouseDown, as beginDraggingSessionWithItems:event:source: requires.
pub(super) fn start(state: &ViewState, event: Id_) {
    // SAFETY: the caller is the genuine AppKit mouseDragged handler.
    let Some(dragged) = (unsafe { NSEvent::from_ptr(event) }) else { return };
    // NSEventTypeLeftMouseDragged=6: another button cannot initiate this press.
    if dragged.event_type() != 6 {
        return;
    }
    let (press, epoch) = {
        let outgoing = state.outgoing_drag.borrow();
        let Some(press) = outgoing.press else { return };
        if state.closing() || outgoing.active.is_some() {
            return;
        }
        (press, outgoing.epoch.clone())
    };
    let pending = {
        let outgoing = state.outgoing_drag.borrow();
        outgoing.press.is_some()
            && outgoing.prepared.is_none()
            && outgoing.active.is_none()
            && outgoing.refreshing.is_none()
    };
    if pending {
        // The first dragged event can already be outside. Settle its queued
        // real input before asking for the offer; a later tick is too late
        // for this NSEvent's native handoff.
        tick_now(state);
    }
    let offer = {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        // Settling can reenter this view. An old dragged callback must not
        // consume an offer belonging to a newer press or loaded source.
        if state.closing()
            || outgoing.press != Some(press)
            || !Rc::ptr_eq(&outgoing.epoch, &epoch)
            || outgoing.prepared.as_ref().is_some_and(|offer| (offer.input, offer.pointer) != press)
            || outgoing.refreshing.is_some()
        {
            return;
        }
        let Some(offer) = outgoing.prepared.take() else { return };
        if outgoing.press != Some((offer.input, offer.pointer)) || outgoing.active.is_some() {
            drop(outgoing);
            refused(state, offer.id, "the prepared native drag press is stale");
            return;
        }
        offer
    };
    let Some(mut offer) = refreshed_offer(state, offer) else { return };
    let id = offer.id;
    let down = {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        let current = outgoing.native_down.as_ref().is_some_and(|down| {
            (down.input, down.pointer) == (offer.input, offer.pointer)
                && outgoing.press == Some((down.input, down.pointer))
                && Rc::ptr_eq(&down.epoch, &outgoing.epoch)
                && Rc::ptr_eq(&outgoing.epoch, &epoch)
                && down.event.window_ptr() == dragged.window_ptr()
        });
        if current { outgoing.native_down.take() } else { None }
    };
    let Some(down) = down else {
        refused(state, id, "the matching genuine mouse-down event is unavailable");
        return;
    };
    let Some(density) = state
        .with_session(|session| session.frame_density())
        .filter(|density| density.is_finite() && *density > 0.0)
    else {
        refused(state, id, "the current window raster density is unavailable");
        return;
    };
    // AppKit derives the drag icon offset from its initiating Down. Pair the
    // same actual Down point with the current bitmap's physical hotspot.
    let result = items(state, &mut offer, down.position, density);
    let (items, keep) = match result {
        Ok(value) => value,
        Err(error) => {
            refused(state, id, &error.to_string());
            return;
        }
    };
    {
        let outgoing = state.outgoing_drag.borrow();
        if state.closing()
            || outgoing.active.is_some()
            || outgoing.press != Some((down.input, down.pointer))
            || !Rc::ptr_eq(&outgoing.epoch, &down.epoch)
        {
            return;
        }
    }
    let event = down.event.clone();
    let epoch = down.epoch.clone();
    state.outgoing_drag.borrow_mut().active = Some(Active {
        pending: Vec::new(),
        epoch: epoch.clone(),
        _down: down.event,
        id,
        effect: offer.effect,
        session: None,
        started: false,
    });
    // SAFETY: current view and its genuinely retained matching mouseDown,
    // with actual NSPasteboardWriting drag items;
    // no Rust RefCell borrow survives this potentially reentrant AppKit call.
    let session: Id_ = unsafe {
        send(
            state.view,
            sel!(c"beginDraggingSessionWithItems:event:source:"),
            (items.as_object(), event.as_object(), state.view),
        )
    };
    // SAFETY: beginDraggingSession returns a live +0 session or nil.
    let session = unsafe { Id::<Object>::retain(session) };
    let Some(session) = session else {
        let current = {
            let mut outgoing = state.outgoing_drag.borrow_mut();
            let current = outgoing
                .active
                .as_ref()
                .is_some_and(|active| active.id == id && Rc::ptr_eq(&active.epoch, &epoch));
            if current {
                outgoing.active = None;
            }
            current
        };
        if current && !state.closing() {
            refused(state, id, "AppKit did not return a dragging session");
        }
        return;
    };
    let pending = {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        let Some(active) =
            outgoing.active.as_mut().filter(|active| active.id == id && Rc::ptr_eq(&active.epoch, &epoch))
        else {
            return;
        };
        // A callback before return was only a recorded observation. Only this
        // exact returned object authorizes its observed begin/end notices.
        active.session = Some(session.clone());
        std::mem::take(&mut active.pending)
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
    for (observed, notice) in pending {
        if observed.as_object() == session.as_object() {
            apply_notice(state, id, session.as_object(), notice);
        }
    }
    // A nonnil object is not a native start. willBegin owns Update(true).
}
fn finish(state: &ViewState, id: u64, accepted: bool) {
    let started = {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        let Some(active) = outgoing.active.as_ref().filter(|active| active.id == id) else { return };
        let started = active.started;
        outgoing.active = None;
        outgoing.press = None;
        outgoing.native_down = None;
        started
    };
    {
        reply(
            state,
            id,
            if started { DataPart::End { value: ReplyValue::Bool(accepted) } } else { DataPart::Cancelled },
        );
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
/// Do not adopt an unknown callback identity while the AppKit begin call
/// has not returned. Retain its fact, then match the actual returned object.
fn observe_notice(state: &ViewState, session: Id_, notice: Notice) {
    let current = {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        let Some(active) = outgoing.active.as_mut() else { return };
        if let Some(live) = &active.session {
            if live.as_object() != session {
                return;
            }
            Some(active.id)
        } else {
            // SAFETY: AppKit supplied this live NSDraggingSession callback arg.
            if let Some(session) = unsafe { Id::<Object>::retain(session) } {
                active.pending.push((session, notice));
            }
            None
        }
    };
    if let Some(id) = current {
        apply_notice(state, id, session, notice);
    }
}
fn apply_notice(state: &ViewState, id: u64, session: Id_, notice: Notice) {
    let action = {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        let epoch = outgoing.epoch.clone();
        let Some(active) = outgoing.active.as_mut().filter(|active| {
            active.id == id
                && Rc::ptr_eq(&active.epoch, &epoch)
                && active.session.as_ref().is_some_and(|live| live.as_object() == session)
        }) else {
            return;
        };
        match notice {
            Notice::Began if !active.started => {
                active.started = true;
                None
            }
            Notice::Began => return,
            Notice::Ended(operation) => Some(
                operation
                    & match active.effect {
                        DragEffect::Copy => 1,
                        DragEffect::Link => 2,
                        DragEffect::Move => 16,
                    }
                    != 0,
            ),
        }
    };
    match action {
        None => reply(state, id, DataPart::Update { value: ReplyValue::Bool(true) }),
        Some(accepted) => finish(state, id, accepted),
    }
}
pub(super) extern "C" fn will_begin(this: Id_, _: Sel, session: Id_, _: NSPoint) {
    let Some(state) = state_of(this) else { return };
    observe_notice(state, session, Notice::Began);
}
pub(super) extern "C" fn ended(this: Id_, _: Sel, session: Id_, _: NSPoint, operation: usize) {
    let Some(state) = state_of(this) else { return };
    observe_notice(state, session, Notice::Ended(operation));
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
        // AppKit requires a nonempty dragging frame even when contents is nil.
        // A hidden preview has no image geometry; use the real view bounds,
        // which remain invisible, rather than inventing a one-pixel image.
        // SAFETY: the live platform view owns these point-space bounds.
        let bounds: NSRect = unsafe { send(state.view, sel!(c"bounds"), ()) };
        if !bounds.size.width.is_finite()
            || !bounds.size.height.is_finite()
            || bounds.size.width <= 0.0
            || bounds.size.height <= 0.0
        {
            return Err(Error::Unavailable("nonempty native drag view bounds"));
        }
        (None, bounds)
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
        // Nil contents hides later items; a zero frame throws NSRangeException.
        // All providers share the same real frame and only the first paints it.
        keep.push(item(provider.as_object(), rect, if first { contents } else { nil() })?);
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
