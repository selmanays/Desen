//! UIKit's external drop boundary. Preview reads only advertised metadata;
//! representation loading starts only inside `performDrop:`. The provider's
//! temporary URL is consumed before its completion returns, through the same
//! file grant registry used by the rest of this native session.

use std::path::PathBuf;

use desen_frame::{ClipboardFormat, DropInput, DropPhase, File, InputKind, InputResult, Modifiers, Point};
use desen_shell_apple::platform::block;
use desen_shell_native::driver::Pending;

use super::ffi::{self, BOOL, NO, Object, YES};
use super::foundation::{NSArray, NSString};
use super::objc::{
    ClassRef, Error, Id, Message, Method, NSPoint, Sel, autoreleasepool, bool_of, method, nil, sel, send,
};
use super::view::{ViewState, state_of};
use crate::runtime::report;

type Id_ = *mut Object;

#[derive(Clone)]
struct Snapshot {
    position: Point,
    modifiers: Modifiers,
    offered: Vec<ClipboardFormat>,
}

impl Snapshot {
    fn input(&self, phase: DropPhase) -> DropInput {
        DropInput {
            phase,
            position: self.position,
            modifiers: self.modifiers,
            offered: self.offered.clone(),
            files: Vec::new(),
            text: None,
        }
    }
}

enum Representation {
    Text,
    File(String),
}

struct Provider {
    object: Id<Object>,
    representation: Representation,
}

enum Loaded {
    File(File),
    Text(String),
    Failed,
}

struct Slot {
    _provider: Id<Object>,
    token: usize,
    kind: Representation,
    value: Option<Loaded>,
}

struct Batch {
    snapshot: Snapshot,
    slots: Vec<Slot>,
    progress: Vec<Id<Object>>,
}

#[derive(Default)]
pub(super) struct State {
    preview: Option<(usize, Snapshot)>,
    next_token: usize,
    batch: Option<Batch>,
    input: Option<u64>,
    consumed: bool,
}

/// The view owns the interaction; UIKit's delegate reference is weak.
///
/// # Safety
/// `view` is a live main-thread UIView implementing our delegate methods.
pub(super) unsafe fn attach(view: Id_) -> Result<Id<Object>, Error> {
    let cls = ClassRef::get(c"UIDropInteraction")?;
    // SAFETY: UIKit's initializer takes its delegate and returns +1 or nil.
    let interaction: Id<Object> = unsafe {
        let raw: Id_ = send(cls.as_object(), sel!(c"alloc"), ());
        Id::from_owned(send(raw, sel!(c"initWithDelegate:"), (view,)))
            .ok_or(Error::Nil("-[UIDropInteraction initWithDelegate:]"))?
    };
    // SAFETY: the interaction and view are live, and this is the main thread.
    unsafe {
        send::<_, ()>(view, sel!(c"addInteraction:"), (interaction.as_ptr(),));
    }
    Ok(interaction)
}

pub(super) fn methods() -> Vec<Method> {
    type Session = extern "C" fn(Id_, Sel, Id_, Id_);
    vec![
        method(c"dropInteraction:canHandleSession:", can_handle as extern "C" fn(Id_, Sel, Id_, Id_) -> BOOL),
        method(c"dropInteraction:sessionDidEnter:", entered as Session),
        method(c"dropInteraction:sessionDidUpdate:", updated as extern "C" fn(Id_, Sel, Id_, Id_) -> Id_),
        method(c"dropInteraction:sessionDidExit:", exited as Session),
        method(c"dropInteraction:performDrop:", perform as Session),
        method(c"dropInteraction:sessionDidEnd:", ended as Session),
        method(c"desenDropLoaded:", loaded as extern "C" fn(Id_, Sel, Id_)),
    ]
}

/// Shared queue delivery observes both incoming Drop receipt IDs and the
/// actual primary pointer IDs used by native outgoing eligibility.
pub(super) fn delivered(state: &ViewState, pending: &Pending, id: Option<u64>) {
    if matches!(pending, Pending::Input(InputKind::Drop(_))) {
        state.external_drop.borrow_mut().input = id;
    }
}

/// The exact input result, collected by the normal native tick path.
pub(super) fn observed(state: &ViewState, inputs: &[InputResult]) {
    let Ok(mut drop) = state.external_drop.try_borrow_mut() else { return };
    if let Some(id) = drop.input.take() {
        drop.consumed = inputs.iter().any(|result| result.id == id && result.consumed);
    }
}

fn cancel_batch(state: &ViewState) {
    let old = state.external_drop.borrow_mut().batch.take();
    if let Some(old) = old {
        for progress in old.progress {
            // SAFETY: these are the real NSProgress objects returned by UIKit.
            // No state borrow is held across cancellation/reentrant callbacks.
            unsafe { send::<_, ()>(progress.as_ptr(), sel!(c"cancel"), ()) };
        }
    }
}

pub(super) fn cancel(state: &ViewState) {
    state.external_drop.borrow_mut().preview = None;
    cancel_batch(state);
}

fn deliver(state: &ViewState, input: DropInput) -> bool {
    // Nested framework callbacks cannot defer an unaccepted activation.
    if state.driver.with_session(|_| ()).is_none() {
        return false;
    }
    {
        let mut drop = state.external_drop.borrow_mut();
        drop.input = None;
        drop.consumed = false;
    }
    state.driver.push(Pending::Input(InputKind::Drop(input)));
    state.drain();
    super::view::tick_now(state);
    super::view::after_messages(state);
    state.external_drop.borrow().consumed
}

/// A hardware snapshot, not the window's last key event. A missing keyboard
/// actually has no held physical modifier keys; a missing platform API fails.
fn modifiers() -> Result<Modifiers, Error> {
    let cls = ClassRef::get(c"GCKeyboard")?;
    // SAFETY: these are the public GCKeyboard/GCPhysicalInputProfile getters;
    // capture duplicates the current state vector before querying its buttons.
    unsafe {
        let keyboard: Id_ = send(cls.as_object(), sel!(c"coalescedKeyboard"), ());
        if keyboard.is_null() {
            return Ok(Modifiers::default());
        }
        let input: Id_ = send(keyboard, sel!(c"keyboardInput"), ());
        if input.is_null() {
            return Err(Error::Unavailable("GCKeyboard.keyboardInput"));
        }
        let snapshot: Id_ = send(input, sel!(c"capture"), ());
        let snapshot = Id::<Object>::retain(snapshot).ok_or(Error::Nil("-[GCKeyboardInput capture]"))?;
        let pressed = |key: isize| {
            let button: Id_ = send(snapshot.as_ptr(), sel!(c"buttonForKeyCode:"), (key,));
            !button.is_null() && bool_of(send::<_, BOOL>(button, sel!(c"isPressed"), ()))
        };
        Ok(Modifiers {
            shift: pressed(ffi::GCKeyCodeLeftShift) || pressed(ffi::GCKeyCodeRightShift),
            ctrl: pressed(ffi::GCKeyCodeLeftControl) || pressed(ffi::GCKeyCodeRightControl),
            alt: pressed(ffi::GCKeyCodeLeftAlt) || pressed(ffi::GCKeyCodeRightAlt),
            cmd: pressed(ffi::GCKeyCodeLeftGUI) || pressed(ffi::GCKeyCodeRightGUI),
        })
    }
}

/// Retains only metadata providers, in the genuine session item order. Text
/// is a single field in DropInput, just as in the platform paste boundary.
fn providers(session: Id_) -> Result<Vec<Provider>, Error> {
    let string_cls = ClassRef::get(c"NSString")?;
    let file_url = NSString::new("public.file-url")?;
    let data = NSString::new("public.data")?;
    let mut providers = Vec::new();
    let mut text = false;
    // SAFETY: UIKit passes a live UIDropSession whose items are UIDragItem
    // objects. Only registered metadata/conformance is read before perform.
    unsafe {
        let items: Id_ = send(session, sel!(c"items"), ());
        if items.is_null() {
            return Ok(providers);
        }
        let count: usize = send(items, sel!(c"count"), ());
        for i in 0..count {
            let item: Id_ = send(items, sel!(c"objectAtIndex:"), (i,));
            let provider: Id_ = send(item, sel!(c"itemProvider"), ());
            let Some(object) = Id::<Object>::retain(provider) else { continue };
            let file = bool_of(send::<_, BOOL>(
                provider,
                sel!(c"hasItemConformingToTypeIdentifier:"),
                (file_url.as_object(),),
            ));
            let string =
                bool_of(send::<_, BOOL>(provider, sel!(c"canLoadObjectOfClass:"), (string_cls.as_object(),)));
            let representation = if string && !file {
                if text {
                    continue;
                }
                text = true;
                Representation::Text
            } else if file
                || bool_of(send::<_, BOOL>(
                    provider,
                    sel!(c"hasRepresentationConformingToTypeIdentifier:fileOptions:"),
                    (data.as_object(), 0usize),
                ))
            {
                let identifiers: Id_ = send(provider, sel!(c"registeredTypeIdentifiers"), ());
                if identifiers.is_null() || send::<_, usize>(identifiers, sel!(c"count"), ()) == 0 {
                    continue;
                }
                let count: usize = send(identifiers, sel!(c"count"), ());
                let kinds: Vec<_> = (0..count)
                    .filter_map(|index| {
                        let identifier: Id_ = send(identifiers, sel!(c"objectAtIndex:"), (index,));
                        NSString::retained(identifier).map(|kind| kind.to_string_lossy())
                    })
                    .collect();
                let url_cls = ClassRef::get(c"NSURL")?;
                let kind = if file
                    && bool_of(send::<_, BOOL>(
                        provider,
                        sel!(c"canLoadObjectOfClass:"),
                        (url_cls.as_object(),),
                    )) {
                    // The exact advertised file URL is actually loadable as
                    // NSURL; request() consumes that object, not its URL bytes.
                    Some("public.file-url".to_owned())
                } else {
                    let type_cls = ClassRef::get(c"UTType")?;
                    let data_type: Id_ =
                        send(type_cls.as_object(), sel!(c"typeWithIdentifier:"), (data.as_object(),));
                    if data_type.is_null() {
                        return Err(Error::Unavailable("UTType public.data"));
                    }
                    // Each selected registered type must itself conform to
                    // data AND have a real representation on this provider.
                    // Another type's conformance is not evidence for this one.
                    kinds.into_iter().find(|kind| {
                        if kind == "public.file-url" {
                            return false;
                        }
                        let Ok(identifier) = NSString::new(kind) else {
                            return false;
                        };
                        let ty: Id_ = send(
                            type_cls.as_object(),
                            sel!(c"typeWithIdentifier:"),
                            (identifier.as_object(),),
                        );
                        !ty.is_null()
                            && bool_of(send::<_, BOOL>(ty, sel!(c"conformsToType:"), (data_type,)))
                            && bool_of(send::<_, BOOL>(
                                provider,
                                sel!(c"hasRepresentationConformingToTypeIdentifier:fileOptions:"),
                                (identifier.as_object(), 0usize),
                            ))
                    })
                };
                let Some(kind) = kind else {
                    continue;
                };
                Representation::File(kind)
            } else {
                continue;
            };
            providers.push(Provider { object, representation });
        }
    }
    Ok(providers)
}

fn snapshot(view: Id_, session: Id_, providers: &[Provider]) -> Result<Snapshot, Error> {
    let modifiers = modifiers()?;
    // SAFETY: this is a live UIDropSession; locationInView takes our UIView
    // and returns an actual CGPoint in its logical-point coordinate space.
    let point: NSPoint = unsafe { send(session, sel!(c"locationInView:"), (view,)) };
    let mut offered = Vec::new();
    if providers.iter().any(|p| matches!(p.representation, Representation::File(_))) {
        offered.push(ClipboardFormat::Files);
    }
    if providers.iter().any(|p| matches!(p.representation, Representation::Text)) {
        offered.push(ClipboardFormat::PlainText);
    }
    let position = Point { x: point.x as f32, y: point.y as f32 };
    if !position.x.is_finite() || !position.y.is_finite() {
        return Err(Error::Unavailable("finite drop position"));
    }
    Ok(Snapshot { position, modifiers, offered })
}

fn preview(view: Id_, session: Id_, phase: DropPhase) -> bool {
    let Some(state) = state_of(view) else { return false };
    if state.driver.is_closing() {
        return false;
    }
    let Ok(providers) = providers(session) else { return false };
    if providers.is_empty() {
        return false;
    }
    let snapshot = match snapshot(view, session, &providers) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            report(&error.to_string());
            return false;
        }
    };
    let changed = state.external_drop.borrow().preview.as_ref().is_none_or(|(id, _)| *id != session as usize);
    if changed {
        leave(view, None);
        cancel_batch(state);
    }
    let input = snapshot.input(if changed { DropPhase::Enter } else { phase });
    state.external_drop.borrow_mut().preview = Some((session as usize, snapshot));
    deliver(state, input)
}

fn leave(view: Id_, session: Option<Id_>) {
    let Some(state) = state_of(view) else { return };
    let old = {
        let mut drop = state.external_drop.borrow_mut();
        if session.is_some_and(|s| drop.preview.as_ref().is_some_and(|(id, _)| *id != s as usize)) {
            return;
        }
        drop.preview.take()
    };
    if let Some((_, mut snapshot)) = old {
        // No UIEvent is delivered with this callback. Read the actual current
        // keyboard state; failure rejects rather than replaying stale flags.
        let Ok(modifiers) = modifiers() else { return };
        snapshot.modifiers = modifiers;
        deliver(state, snapshot.input(DropPhase::Leave));
    }
}

extern "C" fn can_handle(view: Id_, _cmd: Sel, _interaction: Id_, session: Id_) -> BOOL {
    autoreleasepool(|| {
        if state_of(view).is_some_and(|s| !s.driver.is_closing())
            && providers(session).is_ok_and(|providers| !providers.is_empty())
            && modifiers().is_ok()
        {
            YES
        } else {
            NO
        }
    })
}

extern "C" fn entered(view: Id_, _cmd: Sel, _interaction: Id_, session: Id_) {
    autoreleasepool(|| {
        preview(view, session, DropPhase::Enter);
    });
}

extern "C" fn updated(view: Id_, _cmd: Sel, _interaction: Id_, session: Id_) -> Id_ {
    // The returned object belongs to UIKit's caller pool, not a nested pool.
    let accepted = preview(view, session, DropPhase::Over);
    let Ok(cls) = ClassRef::get(c"UIDropProposal") else { return nil() };
    // SAFETY: UIDropOperation is NSUInteger: Cancel=0, Copy=2. The real
    // core preview acceptance alone chooses Copy; this bridge never moves.
    unsafe {
        let raw: Id_ = send(cls.as_object(), sel!(c"alloc"), ());
        let proposal: Id_ = send(raw, sel!(c"initWithDropOperation:"), (if accepted { 2usize } else { 0 },));
        Id::<Object>::from_owned(proposal).map_or_else(nil, Id::autorelease)
    }
}

extern "C" fn exited(view: Id_, _cmd: Sel, _interaction: Id_, session: Id_) {
    autoreleasepool(|| leave(view, Some(session)));
}

extern "C" fn ended(view: Id_, _cmd: Sel, _interaction: Id_, session: Id_) {
    // An accepted provider request is expressly allowed to finish after the
    // session ends. A newer perform/enter or closing view cancels it instead.
    autoreleasepool(|| leave(view, Some(session)));
}

extern "C" fn perform(view: Id_, _cmd: Sel, _interaction: Id_, session: Id_) {
    autoreleasepool(|| {
        let Some(state) = state_of(view) else { return };
        if state.driver.with_session(|_| ()).is_none() {
            return;
        }
        let Ok(providers) = providers(session) else { return };
        if providers.is_empty() {
            return;
        }
        let snapshot = match snapshot(view, session, &providers) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                report(&error.to_string());
                return;
            }
        };
        cancel_batch(state);
        let mut requests = Vec::with_capacity(providers.len());
        {
            let mut drop = state.external_drop.borrow_mut();
            let Some(last) = drop.next_token.checked_add(providers.len()) else {
                report("UIKit drop request identities are exhausted");
                return;
            };
            let mut slots = Vec::with_capacity(providers.len());
            for (index, provider) in providers.into_iter().enumerate() {
                let token = drop.next_token + index + 1;
                let kind = match &provider.representation {
                    Representation::Text => Representation::Text,
                    Representation::File(kind) => Representation::File(kind.clone()),
                };
                slots.push(Slot { _provider: provider.object.clone(), token, kind, value: None });
                requests.push((token, provider));
            }
            drop.next_token = last;
            drop.preview = None;
            drop.batch = Some(Batch { snapshot, slots, progress: Vec::new() });
        }
        for (token, provider) in requests {
            if state.driver.is_closing() {
                return;
            }
            // No Rust state borrow survives the framework request; it may
            // synchronously call our completion on this very thread.
            let progress = match request(view, token, provider) {
                Ok(progress) => progress,
                Err(error) => {
                    report(&error.to_string());
                    complete(view, token, nil(), nil());
                    continue;
                }
            };
            let mut drop = state.external_drop.borrow_mut();
            if let Some(batch) = &mut drop.batch
                && batch.slots.iter().any(|slot| slot.token == token && slot.value.is_none())
            {
                batch.progress.push(progress);
                continue;
            }
            // Completion may have run synchronously or replaced the batch.
            std::mem::drop(drop);
            // SAFETY: the returned progress is live; no RefCell is borrowed.
            unsafe { send::<_, ()>(progress.as_ptr(), sel!(c"cancel"), ()) };
        }
    });
}

fn request(view: Id_, token: usize, provider: Provider) -> Result<Id<Object>, Error> {
    // SAFETY: requests occur only inside performDrop. The real provider may
    // copy our block, retaining the view for that copy's callback lifetime.
    let progress: Id_ = unsafe {
        block::with_completion(view, token, completed, |done| -> Result<Id_, Error> {
            match provider.representation {
                Representation::Text => {
                    let cls = ClassRef::get(c"NSString")?;
                    Ok(send(
                        provider.object.as_ptr(),
                        sel!(c"loadObjectOfClass:completionHandler:"),
                        (cls.as_object(), done),
                    ))
                }
                Representation::File(kind) if kind == "public.file-url" => {
                    let cls = ClassRef::get(c"NSURL")?;
                    Ok(send(
                        provider.object.as_ptr(),
                        sel!(c"loadObjectOfClass:completionHandler:"),
                        (cls.as_object(), done),
                    ))
                }
                Representation::File(kind) => {
                    let kind = NSString::new(&kind)?;
                    Ok(send(
                        provider.object.as_ptr(),
                        sel!(c"loadFileRepresentationForTypeIdentifier:completionHandler:"),
                        (kind.as_object(), done),
                    ))
                }
            }
        })?
    };
    // SAFETY: the returned NSProgress is +0 or nil.
    unsafe { Id::retain(progress).ok_or(Error::Nil("NSItemProvider load progress")) }
}

extern "C" fn completed(view: Id_, token: usize, value: Id_, error: Id_) {
    autoreleasepool(|| {
        let Ok(number) = ClassRef::get(c"NSNumber") else { return };
        let Ok(null) = ClassRef::get(c"NSNull") else { return };
        // SAFETY: Foundation's factories return +0 objects; the array retains
        // its values. Synchronous main-thread delivery keeps a provider's
        // temporary file valid until Files::record reads or opens the grant.
        unsafe {
            let id: Id_ = send(number.as_object(), sel!(c"numberWithUnsignedInteger:"), (token,));
            let null: Id_ = send(null.as_object(), sel!(c"null"), ());
            let Ok(message) = NSArray::of(&[
                id,
                if value.is_null() { null } else { value },
                if error.is_null() { null } else { error },
            ]) else {
                return;
            };
            send::<_, ()>(
                view,
                sel!(c"performSelectorOnMainThread:withObject:waitUntilDone:"),
                (sel!(c"desenDropLoaded:"), message.as_object(), YES),
            );
        }
    });
}

extern "C" fn loaded(view: Id_, _cmd: Sel, message: Id_) {
    autoreleasepool(|| {
        // SAFETY: this selector receives only our three-object array above.
        unsafe {
            let token: Id_ = send(message, sel!(c"objectAtIndex:"), (0usize,));
            let token: usize = send(token, sel!(c"unsignedIntegerValue"), ());
            let value: Id_ = send(message, sel!(c"objectAtIndex:"), (1usize,));
            let error: Id_ = send(message, sel!(c"objectAtIndex:"), (2usize,));
            let Ok(cls) = ClassRef::get(c"NSNull") else { return };
            let null: Id_ = send(cls.as_object(), sel!(c"null"), ());
            complete(
                view,
                token,
                if value == null { nil() } else { value },
                if error == null { nil() } else { error },
            );
        }
    });
}

fn complete(view: Id_, token: usize, value: Id_, error: Id_) {
    let Some(state) = state_of(view) else { return };
    if state.driver.is_closing() {
        return;
    }
    let file =
        {
            let drop = state.external_drop.borrow();
            let Some(slot) = drop.batch.as_ref().and_then(|batch| {
                batch.slots.iter().find(|slot| slot.token == token && slot.value.is_none())
            }) else {
                return;
            };
            match &slot.kind {
                Representation::Text => None,
                Representation::File(kind) => Some(kind.clone()),
            }
        };
    let result = if !error.is_null() || value.is_null() {
        report("UIKit could not load an offered drop representation");
        Loaded::Failed
    } else if let Some(kind) = file {
        match file_record(state, value, &kind) {
            Ok(file) => Loaded::File(file),
            Err(message) => {
                report(&message);
                Loaded::Failed
            }
        }
    } else {
        // SAFETY: loadObjectOfClass: used NSString for this slot.
        unsafe { NSString::retained(value) }
            .map_or(Loaded::Failed, |text| Loaded::Text(text.to_string_lossy()))
    };
    let finished = {
        let mut drop = state.external_drop.borrow_mut();
        let Some(batch) = &mut drop.batch else { return };
        let Some(slot) = batch.slots.iter_mut().find(|slot| slot.token == token && slot.value.is_none())
        else {
            return;
        };
        slot.value = Some(result);
        if batch.slots.iter().all(|slot| slot.value.is_some()) { drop.batch.take() } else { None }
    };
    if let Some(batch) = finished {
        let mut input = batch.snapshot.input(DropPhase::Drop);
        for slot in batch.slots {
            match slot.value {
                Some(Loaded::File(file)) => input.files.push(file),
                Some(Loaded::Text(text)) => input.text = Some(text),
                _ => {}
            }
        }
        if !input.files.is_empty() || input.text.is_some() {
            deliver(state, input);
        } else {
            deliver(state, batch.snapshot.input(DropPhase::Leave));
        }
    }
}

fn file_record(state: &ViewState, url: Id_, kind: &str) -> Result<File, String> {
    // SAFETY: a file representation completion gives a live NSURL. The
    // provider's lifetime ends only after our synchronous callback returns.
    unsafe {
        if !bool_of(send::<_, BOOL>(url, sel!(c"isFileURL"), ())) {
            return Err("UIKit returned a non-file drop URL".into());
        }
        let path = NSString::retained(send(url, sel!(c"path"), ()))
            .ok_or_else(|| "UIKit returned a drop URL without a path".to_owned())?;
        let path = PathBuf::from(path.to_string_lossy());
        let scoped = bool_of(send::<_, BOOL>(url, sel!(c"startAccessingSecurityScopedResource"), ()));
        let mime = if kind == "public.file-url" {
            path.extension().and_then(|ext| ext.to_str()).and_then(extension_mime_type)
        } else {
            mime_type(kind)
        };
        let result = state
            .files
            .try_borrow_mut()
            .map_err(|_| "the native file grant registry is busy".to_owned())
            .and_then(|mut files| files.record(&path, mime).map_err(|error| error.0));
        if scoped {
            send::<_, ()>(url, sel!(c"stopAccessingSecurityScopedResource"), ());
        }
        result
    }
}

fn mime_type(identifier: &str) -> Option<String> {
    let identifier = NSString::new(identifier).ok()?;
    let cls = ClassRef::get(c"UTType").ok()?;
    // SAFETY: the registered identifier is a real NSString; UTType returns
    // its actual MIME metadata or nil, leaving Files' normal unknown type.
    unsafe {
        let ty: Id_ = send(cls.as_object(), sel!(c"typeWithIdentifier:"), (identifier.as_object(),));
        if ty.is_null() {
            return None;
        }
        NSString::retained(send(ty, sel!(c"preferredMIMEType"), ())).map(|text| text.to_string_lossy())
    }
}

fn extension_mime_type(extension: &str) -> Option<String> {
    let extension = NSString::new(extension).ok()?;
    let cls = ClassRef::get(c"UTType").ok()?;
    // SAFETY: actual granted URL extension; UTType owns the real MIME mapping.
    unsafe {
        let ty: Id_ = send(cls.as_object(), sel!(c"typeWithFilenameExtension:"), (extension.as_object(),));
        if ty.is_null() {
            return None;
        }
        NSString::retained(send(ty, sel!(c"preferredMIMEType"), ())).map(|text| text.to_string_lossy())
    }
}

/// Checked in the existing native smoke ABI stage, while UIKit is loaded.
pub fn check_methods() -> Result<(), String> {
    use super::objc::{protocol_method_types, strip_offsets};
    for method in methods().into_iter().filter(|method| !method.sel.to_bytes().starts_with(b"desen")) {
        // UIDropInteraction.h declares every delegate callback @optional.
        let expected = protocol_method_types(c"UIDropInteractionDelegate", method.sel, false)
            .ok_or_else(|| format!("UIDropInteractionDelegate does not declare {:?}", method.sel))?;
        if method.types != strip_offsets(&expected) {
            return Err(format!("{:?} is {} where UIKit declares {expected}", method.sel, method.types));
        }
    }
    Ok(())
}
