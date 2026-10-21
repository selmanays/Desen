//! The view's keyboard (09 §4.4 item 5, 06 §6): presses, releases and
//! modifier keys as `key` inputs.
//!
//! - A Command chord comes through `performKeyEquivalent:`, before the
//!   menus: the core's key chain turns ⌘C, ⌘X and ⌘V into clipboard
//!   commands (06 §6.6 step 10), so they reach it as keys. The chords the
//!   system keeps ([`keys::is_reserved`]) go on to the menus.
//! - Every other press comes through `keyDown:`; a reserved chord no menu
//!   took goes on along the responder chain. While a text input has focus
//!   the input method has the press first ([`super::text`]).
//! - Releases come through `keyUp:`; `DesenApplication` delivers those
//!   AppKit drops while Command is held.
//! - Shift, Control, Option and Command come through `flagsChanged:`.

use desen_core::interaction::keys::clipboard_command;
use desen_frame::{ClipboardCommand, InputKind, KeyPhase, Os};

use super::appkit::{self, NSEvent};
use super::ffi::{BOOL, NO, Object, YES};
use super::objc::{ClassRef, Message, Method, Sel, autoreleasepool, method, sel, send, send_super};
use super::text;
use super::view::{Pending, ViewState, after_messages};
use crate::events::modifiers;
use crate::keys::{self, KeyFields};

type Id_ = *mut Object;

/// The keyboard methods `DesenView` overrides.
pub fn methods() -> Vec<Method> {
    type Event = extern "C" fn(Id_, Sel, Id_);
    vec![
        method(c"keyDown:", key_down as Event),
        method(c"keyUp:", key_up as Event),
        method(c"flagsChanged:", flags_changed as Event),
        method(c"performKeyEquivalent:", perform_key_equivalent as extern "C" fn(Id_, Sel, Id_) -> BOOL),
    ]
}

/// Sends a press to the core. While a text input has focus the input
/// method has it first and decides what it becomes (09 §6.3); a Command
/// chord is always a key. Otherwise the press goes as it is, unless the
/// shell never sends it: a key without a name or a dead key.
///
/// # Safety
/// `event` is the live NSEvent AppKit passed to the handler.
unsafe fn press(state: &ViewState, this: Id_, event: Id_, fields: &KeyFields) {
    let command = modifiers(fields.modifier_flags).cmd;
    let input = if keys::is_dead(fields) { None } else { keys::key_input(fields, KeyPhase::Down) };
    if command || !state.text.borrow().uses_input_method() {
        let Some(mut input) = input else { return };
        // Every press of mod+v carries what the clipboard holds now (09
        // §4.4 item 6); the core's key chain matches it as it matches
        // the paste chord.
        if clipboard_command(&input, Os::Macos) == Some(ClipboardCommand::Paste) {
            input.clipboard = Some(state.paste_content());
        }
        state.keys.borrow_mut().pressed(fields.key_code, &input);
        state.deliver(Pending::Input(InputKind::Key(input)));
        after_messages(state);
        return;
    }
    state.text.borrow_mut().begin_press(input);
    // SAFETY: forwarded to the caller.
    unsafe { text::interpret(this, event) };
    // The input method may have closed the view: its press then came to
    // nothing, and nothing of it goes.
    if state.closing() {
        return;
    }
    let pressed = state.text.borrow_mut().end_press();
    if let Some(sent) = &pressed.sent {
        state.keys.borrow_mut().pressed(fields.key_code, sent);
    }
    for input in pressed.inputs {
        state.deliver(Pending::Input(input));
    }
    after_messages(state);
}

extern "C" fn key_down(this: Id_, _cmd: Sel, event: Id_) {
    autoreleasepool(|| {
        let Some(state) = text::open(this) else { return };
        // SAFETY: AppKit passes a live NSEvent for the handler's duration.
        let Some(e) = (unsafe { NSEvent::from_ptr(event) }) else { return };
        let fields = e.key_fields();
        if keys::is_reserved(&fields) {
            // No menu took it: the responder chain has it, as in any view.
            if let Ok(superclass) = ClassRef::get(c"NSView") {
                // SAFETY: `-[NSResponder keyDown:]` takes an NSEvent;
                // NSView is our direct superclass.
                unsafe { send_super::<_, ()>(this, superclass, sel!(c"keyDown:"), (event,)) }
            }
            return;
        }
        // SAFETY: AppKit's event, for the handler's duration.
        unsafe { press(state, this, event, &fields) };
    })
}

extern "C" fn key_up(this: Id_, _cmd: Sel, event: Id_) {
    autoreleasepool(|| {
        let Some(state) = text::open(this) else { return };
        // SAFETY: AppKit passes a live NSEvent for the handler's duration.
        let Some(e) = (unsafe { NSEvent::from_ptr(event) }) else { return };
        let released = state.keys.borrow_mut().released(e.key_code(), modifiers(e.modifier_flags()));
        if let Some(up) = released {
            state.deliver(Pending::Input(InputKind::Key(up)));
            after_messages(state);
        }
    })
}

extern "C" fn flags_changed(this: Id_, _cmd: Sel, event: Id_) {
    autoreleasepool(|| {
        let Some(state) = text::open(this) else { return };
        // SAFETY: AppKit passes a live NSEvent for the handler's duration.
        let Some(e) = (unsafe { NSEvent::from_ptr(event) }) else { return };
        let code = e.key_code();
        let Some(input) = keys::modifier_input(code, e.modifier_flags()) else { return };
        let send = {
            let mut down = state.keys.borrow_mut();
            match input.kind {
                KeyPhase::Down if !down.is_down(code) => {
                    down.pressed(code, &input);
                    Some(input)
                }
                KeyPhase::Down => None,
                KeyPhase::Up => down.released(code, input.modifiers),
            }
        };
        if let Some(input) = send {
            state.deliver(Pending::Input(InputKind::Key(input)));
            after_messages(state);
        }
    })
}

/// Command chords, before the menus see them: the key window's first
/// responder takes every one the system does not keep.
extern "C" fn perform_key_equivalent(this: Id_, _cmd: Sel, event: Id_) -> BOOL {
    autoreleasepool(|| {
        let Some(state) = text::open(this) else { return NO };
        // SAFETY: AppKit passes a live NSEvent for the call's duration.
        let Some(e) = (unsafe { NSEvent::from_ptr(event) }) else { return NO };
        // SAFETY: `this` is a live view; main thread.
        let Some(window) = (unsafe { appkit::view_window(this) }) else { return NO };
        // SAFETY: `-firstResponder` returns a +0 NSResponder or nil.
        let first: Id_ = unsafe { send(window.as_object(), sel!(c"firstResponder"), ()) };
        let fields = e.key_fields();
        if !keys::takes_key_equivalent(&fields, window.is_key(), first == this) {
            return NO;
        }
        // SAFETY: AppKit's event, for the call's duration.
        unsafe { press(state, this, event, &fields) };
        YES
    })
}
