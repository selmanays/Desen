//! The view as an `NSTextInputClient` (09 §6): the input methods (IMEs,
//! dead keys, dictation, the character viewer) see the focused text
//! input's document through it, and what they do goes to the core as
//! text events and key inputs ([`crate::text_input`]).
//!
//! The view offers its input context only while an editable, non-secure
//! text input has focus; otherwise keys go straight to the core. A secure
//! input turns on the system's secure event input while its window is key.

use desen_frame::InputKind;

use super::appkit::{self, NSApplication};
use super::ffi::{self, BOOL, Object};
use super::foundation::{NSArray, NSString};
use super::objc::{
    ClassRef, Id, MainThread, Message, Method, NSPoint, NSRange, NSRect, Sel, autoreleasepool, bool_of,
    method, nil, sel, send, send_super, to_bool,
};
use super::view::{Pending, ViewState, after_messages, state_of};
use crate::text_input::{Applied, Range16};

type Id_ = *mut Object;

/// `NSNotFound`.
pub const NOT_FOUND: usize = isize::MAX as usize;

/// The `NSTextInputClient` methods and `inputContext`.
pub fn methods() -> Vec<Method> {
    vec![
        method(c"insertText:replacementRange:", insert_text as extern "C" fn(Id_, Sel, Id_, NSRange)),
        method(c"doCommandBySelector:", do_command as extern "C" fn(Id_, Sel, Sel)),
        method(
            c"setMarkedText:selectedRange:replacementRange:",
            set_marked_text as extern "C" fn(Id_, Sel, Id_, NSRange, NSRange),
        ),
        method(c"unmarkText", unmark_text as extern "C" fn(Id_, Sel)),
        method(c"selectedRange", selected_range as extern "C" fn(Id_, Sel) -> NSRange),
        method(c"markedRange", marked_range as extern "C" fn(Id_, Sel) -> NSRange),
        method(c"hasMarkedText", has_marked_text as extern "C" fn(Id_, Sel) -> BOOL),
        method(
            c"attributedSubstringForProposedRange:actualRange:",
            substring as extern "C" fn(Id_, Sel, NSRange, *mut NSRange) -> Id_,
        ),
        method(c"validAttributesForMarkedText", valid_attributes as extern "C" fn(Id_, Sel) -> Id_),
        method(
            c"firstRectForCharacterRange:actualRange:",
            first_rect as extern "C" fn(Id_, Sel, NSRange, *mut NSRange) -> NSRect,
        ),
        method(c"characterIndexForPoint:", character_index as extern "C" fn(Id_, Sel, NSPoint) -> usize),
        method(c"inputContext", input_context as extern "C" fn(Id_, Sel) -> Id_),
    ]
}

/// An `NSRange` as a range, or `None` for `NSNotFound`.
pub fn range_of(r: NSRange) -> Option<Range16> {
    (r.location != NOT_FOUND).then(|| Range16::new(r.location, r.location.saturating_add(r.length)))
}

pub fn ns_range(r: Option<Range16>) -> NSRange {
    match r {
        Some(r) => NSRange { location: r.start, length: r.len() },
        None => NSRange { location: NOT_FOUND, length: 0 },
    }
}

/// The text of an `NSString` or an `NSAttributedString`.
///
/// # Safety
/// `object` is nil or a live NSString or NSAttributedString.
unsafe fn text_of(object: Id_) -> String {
    if object.is_null() {
        return String::new();
    }
    let Ok(attributed) = ClassRef::get(c"NSAttributedString") else { return String::new() };
    // SAFETY: `-isKindOfClass:` takes a Class and returns BOOL;
    // `-[NSAttributedString string]` returns a +0 NSString.
    unsafe {
        let is_attributed =
            bool_of(send::<_, BOOL>(object, sel!(c"isKindOfClass:"), (attributed.as_object(),)));
        let string: Id_ = if is_attributed { send(object, sel!(c"string"), ()) } else { object };
        NSString::retained(string).map(|s| s.to_string_lossy()).unwrap_or_default()
    }
}

/// The view's state while the view is open: once it closed, nothing the
/// input method calls changes its text input.
pub(super) fn open(this: Id_) -> Option<&'static ViewState> {
    state_of(this).filter(|state| !state.closing())
}

/// Sends what a call made and plans the next tick; nothing once the view
/// closed.
fn send_inputs(state: &ViewState, inputs: Vec<InputKind>) {
    if inputs.is_empty() || state.closing() {
        return;
    }
    for input in inputs {
        state.deliver(Pending::Input(input));
    }
    after_messages(state);
}

extern "C" fn insert_text(this: Id_, _cmd: Sel, string: Id_, replacement: NSRange) {
    autoreleasepool(|| {
        let Some(state) = open(this) else { return };
        // SAFETY: AppKit passes an NSString or NSAttributedString.
        let text = unsafe { text_of(string) };
        let inputs = state.text.borrow_mut().insert_text(&text, range_of(replacement));
        send_inputs(state, inputs);
    })
}

/// A command goes as the press's `key` input once the press ends
/// ([`crate::text_input::TextInputClient::do_command`]).
extern "C" fn do_command(this: Id_, _cmd: Sel, _selector: Sel) {
    if let Some(state) = open(this) {
        state.text.borrow_mut().do_command();
    }
}

extern "C" fn set_marked_text(this: Id_, _cmd: Sel, string: Id_, selected: NSRange, replacement: NSRange) {
    autoreleasepool(|| {
        let Some(state) = open(this) else { return };
        // SAFETY: AppKit passes an NSString or NSAttributedString.
        let text = unsafe { text_of(string) };
        let selected = range_of(selected).unwrap_or_default();
        let inputs = state.text.borrow_mut().set_marked_text(&text, selected, range_of(replacement));
        send_inputs(state, inputs);
    })
}

extern "C" fn unmark_text(this: Id_, _cmd: Sel) {
    let Some(state) = open(this) else { return };
    let inputs = state.text.borrow_mut().unmark_text();
    send_inputs(state, inputs);
}

extern "C" fn selected_range(this: Id_, _cmd: Sel) -> NSRange {
    ns_range(state_of(this).and_then(|s| s.text.borrow().selected_range()))
}

extern "C" fn marked_range(this: Id_, _cmd: Sel) -> NSRange {
    ns_range(state_of(this).and_then(|s| s.text.borrow().marked_range()))
}

extern "C" fn has_marked_text(this: Id_, _cmd: Sel) -> BOOL {
    to_bool(state_of(this).is_some_and(|s| s.text.borrow().marked_range().is_some()))
}

extern "C" fn substring(this: Id_, _cmd: Sel, range: NSRange, actual: *mut NSRange) -> Id_ {
    let Some(state) = state_of(this) else { return nil() };
    let Some((text, found)) = range_of(range).and_then(|r| state.text.borrow().substring(r)) else {
        return nil();
    };
    if !actual.is_null() {
        // SAFETY: a non-NULL `actualRange` points at an NSRange the caller
        // owns for the call.
        unsafe { actual.write(ns_range(Some(found))) };
    }
    let Ok(string) = NSString::new(&text) else { return nil() };
    let Ok(cls) = ClassRef::get(c"NSAttributedString") else { return nil() };
    // SAFETY: `+alloc` returns +1; `-initWithString:` takes an NSString
    // and returns +1 or nil. The result goes back +0 through the pool.
    unsafe {
        let raw: Id_ = send(cls.as_object(), sel!(c"alloc"), ());
        let attributed: Id_ = send(raw, sel!(c"initWithString:"), (string.as_object(),));
        Id::from_owned(attributed).map_or_else(nil, Id::autorelease)
    }
}

/// No attributes: the core draws the preedit's underline itself (09 §3.3).
extern "C" fn valid_attributes(_this: Id_, _cmd: Sel) -> Id_ {
    NSArray::of(&[]).map_or_else(|_| nil(), |array| array.autorelease().cast())
}

/// Where the input method's window goes: the caret box of the session
/// (09 §6.1 item 2), in screen coordinates.
extern "C" fn first_rect(this: Id_, _cmd: Sel, range: NSRange, actual: *mut NSRange) -> NSRect {
    let Some(state) = state_of(this) else { return NSRect::default() };
    let Some(caret) = state.text.borrow().caret() else { return NSRect::default() };
    if !actual.is_null() {
        // SAFETY: a non-NULL `actualRange` points at an NSRange the caller
        // owns for the call.
        unsafe { actual.write(range) };
    }
    // SAFETY: `this` is a live view; main thread.
    let Some(window) = (unsafe { appkit::view_window(this) }) else { return NSRect::default() };
    let rect = NSRect::new(
        f64::from(caret.x),
        f64::from(caret.y),
        f64::from(caret.width).max(1.0),
        f64::from(caret.height),
    );
    // SAFETY: as above.
    let in_window = unsafe { appkit::view_rect_to_window(this, rect) };
    window.rect_to_screen(in_window)
}

/// The core lays text out; the shell cannot tell a character from a point.
extern "C" fn character_index(_this: Id_, _cmd: Sel, _point: NSPoint) -> usize {
    NOT_FOUND
}

/// The view's input context while the input method takes part, else nil:
/// keys then go straight to the core.
extern "C" fn input_context(this: Id_, _cmd: Sel) -> Id_ {
    if !open(this).is_some_and(|s| s.text.borrow().uses_input_method()) {
        return nil();
    }
    own_input_context(this)
}

/// The context NSView keeps for a text input client, whatever
/// `inputContext` answers now.
fn own_input_context(this: Id_) -> Id_ {
    let Ok(superclass) = ClassRef::get(c"NSView") else { return nil() };
    // SAFETY: `-[NSView inputContext]` returns a +0 NSTextInputContext or
    // nil; NSView is our direct superclass.
    unsafe { send_super(this, superclass, sel!(c"inputContext"), ()) }
}

/// Lets the input method act on a press: `interpretKeyEvents:` with the
/// event, during which the calls above arrive.
///
/// # Safety
/// `event` is the live NSEvent AppKit passed to `keyDown:`.
pub unsafe fn interpret(this: Id_, event: Id_) {
    let Ok(events) = NSArray::of(&[event]) else { return };
    // SAFETY: `-interpretKeyEvents:` takes an NSArray of NSEvents.
    unsafe { send::<_, ()>(this, sel!(c"interpretKeyEvents:"), (events.as_object(),)) }
}

/// The window closes: the session ends as at the core's `Close`, and
/// AppKit hears of it the same way. False while the text input is
/// borrowed: then nothing is closed, and the caller reports that as a
/// failure.
pub fn closed(state: &ViewState) -> bool {
    let Ok(mut text) = state.text.try_borrow_mut() else { return false };
    let closed = text.end();
    drop(text);
    applied(state, closed);
    true
}

/// Tells AppKit what applying a session changed.
pub fn applied(state: &ViewState, applied: Applied) {
    let this = state.view;
    let context = own_input_context(this);
    if !context.is_null() {
        if applied.discard {
            // What the input method does in answer is not heard. It calls
            // back into the view, so no borrow is held across the send.
            state.text.borrow_mut().set_discarding(true);
            // SAFETY: `-discardMarkedText` takes nothing; the document has
            // already dropped its marked range, as AppKit asks.
            unsafe { send::<_, ()>(context, sel!(c"discardMarkedText"), ()) };
            state.text.borrow_mut().set_discarding(false);
        }
        if applied.changed {
            // SAFETY: `-invalidateCharacterCoordinates` takes nothing.
            unsafe { send::<_, ()>(context, sel!(c"invalidateCharacterCoordinates"), ()) };
        }
    }
    if applied.context_changed
        && let Ok(mt) = MainThread::get()
        && let Ok(app) = NSApplication::shared(mt)
    {
        // AppKit takes the key window's input context anew when it updates
        // its windows.
        // SAFETY: `-updateWindows` takes nothing; main thread.
        unsafe { send::<_, ()>(app.as_object(), sel!(c"updateWindows"), ()) }
    }
}

/// Turns the system's secure event input on or off, keeping the calls
/// balanced: on while a secure input has focus in the key window.
pub fn secure_input(state: &ViewState, on: bool) {
    let change = state.secure.borrow_mut().want(on);
    match change {
        // SAFETY: both take nothing and return an OSStatus; the state
        // keeps every enable matched by one disable.
        Some(true) => unsafe {
            ffi::EnableSecureEventInput();
        },
        // SAFETY: as above.
        Some(false) => unsafe {
            ffi::DisableSecureEventInput();
        },
        None => {}
    }
}
