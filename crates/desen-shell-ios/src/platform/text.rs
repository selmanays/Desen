//! The view as UIKit's text input client (09 §6): `UITextInput` and its
//! `UIKeyInput` and `UITextInputTraits` over the shared document of the
//! focused input ([`TextInputClient`]). Positions and ranges are UTF-16
//! offsets, carried by two run-time classes, `DesenTextPosition` and
//! `DesenTextRange`. The core draws the caret, the selection and the
//! touch handles; the view shows no selection of its own (09 §6.1).
//!
//! Methods that return an object return it autoreleased, and so run in
//! UIKit's pool, never one of their own.

use std::ffi::CStr;
use std::sync::OnceLock;

use desen_frame::{
    ClipboardCommand, ClipboardInput, InputKind, KeyInput, KeyPhase, Modifiers, TextInputPhase,
    TextInputSession,
};
use desen_shell_apple::platform::block;
use desen_shell_apple::text_input::{Applied, Change, Range16, TextInputClient, Ticket};
use desen_shell_native::driver::Pending;

use super::ffi::{self, BOOL, NO, Object, YES};
use super::foundation::{NSArray, NSString};
use super::objc::{
    ClassBuilder, ClassRef, Error, Id, Message, Method, NSPoint, NSRange, NSRect, Sel, autoreleasepool,
    bool_of, ivar_offset, method, nil, object_type, sel, send,
};
use super::view::{ViewState, state_of};
use crate::keyboard::{self, Content, Traits};
use crate::runtime::report;

object_type!(DesenTextPosition, DesenTextRange);

type Id_ = *mut Object;

const OFFSET_IVAR: &CStr = c"desenOffset";
const START_IVAR: &CStr = c"desenStart";
const END_IVAR: &CStr = c"desenEnd";

/// `NSComparisonResult`.
const ASCENDING: isize = -1;
const SAME: isize = 0;
const DESCENDING: isize = 1;

/// `UITextLayoutDirection` and `UITextStorageDirection` share their
/// values: forward and right are later in the document, backward and
/// left earlier; up is earlier, down later.
fn later(direction: isize) -> bool {
    matches!(direction, 0 | 2 | 5)
}

/// `NSWritingDirectionNatural`.
const WRITING_NATURAL: isize = -1;

static POSITION: OnceLock<Result<(ClassRef, isize), Error>> = OnceLock::new();
static RANGE: OnceLock<Result<(ClassRef, isize, isize), Error>> = OnceLock::new();

fn position_class() -> Result<(ClassRef, isize), Error> {
    POSITION
        .get_or_init(|| {
            let mut builder = ClassBuilder::new(c"DesenTextPosition", ClassRef::get(c"UITextPosition")?)?;
            builder.add_ivar::<isize>(OFFSET_IVAR)?;
            let cls = builder.register();
            Ok((cls, ivar_offset(cls, OFFSET_IVAR)?))
        })
        .clone()
}

fn range_class() -> Result<(ClassRef, isize, isize), Error> {
    RANGE
        .get_or_init(|| {
            let mut builder = ClassBuilder::new(c"DesenTextRange", ClassRef::get(c"UITextRange")?)?;
            builder.add_ivar::<isize>(START_IVAR)?;
            builder.add_ivar::<isize>(END_IVAR)?;
            let methods = [
                method(c"start", range_start as extern "C" fn(Id_, Sel) -> Id_),
                method(c"end", range_end as extern "C" fn(Id_, Sel) -> Id_),
                method(c"isEmpty", range_is_empty as extern "C" fn(Id_, Sel) -> BOOL),
            ];
            for m in &methods {
                // SAFETY: the IMPs' signatures are UITextRange's getters'.
                unsafe { builder.add_method(m)? };
            }
            let cls = builder.register();
            Ok((cls, ivar_offset(cls, START_IVAR)?, ivar_offset(cls, END_IVAR)?))
        })
        .clone()
}

/// Reads the `isize` ivar at `offset` of `object`.
///
/// # Safety
/// `object` is a live instance of the class whose ivar is at `offset`.
unsafe fn ivar(object: Id_, offset: isize) -> isize {
    // SAFETY: the caller vouches for the instance and the offset.
    unsafe { object.cast::<u8>().offset(offset).cast::<isize>().read() }
}

/// # Safety
/// As for [`ivar`].
unsafe fn set_ivar(object: Id_, offset: isize, value: isize) {
    // SAFETY: the caller vouches for the instance and the offset.
    unsafe { object.cast::<u8>().offset(offset).cast::<isize>().write(value) }
}

/// Whether `object` is an instance of `cls` (or of a subclass).
fn is_kind(object: Id_, cls: ClassRef) -> bool {
    // SAFETY: `-isKindOfClass:` takes a Class and returns BOOL; `object`
    // is nil or a live object UIKit handed us.
    !object.is_null()
        && bool_of(unsafe { send::<_, BOOL>(object, sel!(c"isKindOfClass:"), (cls.as_object(),)) })
}

/// A new autoreleased position at `offset`.
fn position(offset: usize) -> Id_ {
    let Ok((cls, ivar_at)) = position_class() else { return nil() };
    // SAFETY: `+new` returns +1; the ivar is ours; the pool takes the
    // reference.
    unsafe {
        let object: Id_ = send(cls.as_object(), sel!(c"new"), ());
        let Some(object) = Id::<Object>::from_owned(object) else { return nil() };
        set_ivar(object.as_ptr(), ivar_at, offset as isize);
        object.autorelease()
    }
}

/// The offset of a position of ours; `None` for anything else.
fn offset_of(object: Id_) -> Option<usize> {
    let (cls, ivar_at) = position_class().ok()?;
    if !is_kind(object, cls) {
        return None;
    }
    // SAFETY: an instance of our position class.
    usize::try_from(unsafe { ivar(object, ivar_at) }).ok()
}

/// A new autoreleased range.
fn range(r: Range16) -> Id_ {
    let Ok((cls, start_at, end_at)) = range_class() else { return nil() };
    // SAFETY: as in `position`.
    unsafe {
        let object: Id_ = send(cls.as_object(), sel!(c"new"), ());
        let Some(object) = Id::<Object>::from_owned(object) else { return nil() };
        set_ivar(object.as_ptr(), start_at, r.start as isize);
        set_ivar(object.as_ptr(), end_at, r.end as isize);
        object.autorelease()
    }
}

/// The span of a range of ours; `None` for anything else.
fn range_of(object: Id_) -> Option<Range16> {
    let (cls, start_at, end_at) = range_class().ok()?;
    if !is_kind(object, cls) {
        return None;
    }
    // SAFETY: an instance of our range class.
    let (start, end) = unsafe { (ivar(object, start_at), ivar(object, end_at)) };
    Some(Range16::new(usize::try_from(start).ok()?, usize::try_from(end).ok()?))
}

extern "C" fn range_start(this: Id_, _cmd: Sel) -> Id_ {
    range_of(this).map_or_else(nil, |r| position(r.start))
}

extern "C" fn range_end(this: Id_, _cmd: Sel) -> Id_ {
    range_of(this).map_or_else(nil, |r| position(r.end))
}

extern "C" fn range_is_empty(this: Id_, _cmd: Sel) -> BOOL {
    if range_of(this).is_none_or(Range16::is_empty) { YES } else { NO }
}

/// The text of an `NSString` UIKit handed us; nil is empty.
fn string(object: Id_) -> String {
    // SAFETY: nil or a live +0 NSString for the call.
    unsafe { NSString::retained(object) }.map(|s| s.to_string_lossy()).unwrap_or_default()
}

/// A new autoreleased `NSString`.
fn ns_string(text: &str) -> Id_ {
    NSString::new(text).map_or_else(|_| nil(), |s| s.autorelease().cast())
}

/// The methods the view adds as a text input client.
pub fn methods() -> Vec<Method> {
    type Obj0 = extern "C" fn(Id_, Sel) -> Id_;
    type Obj1 = extern "C" fn(Id_, Sel, Id_) -> Id_;
    type Void1 = extern "C" fn(Id_, Sel, Id_);
    type Int0 = extern "C" fn(Id_, Sel) -> isize;
    vec![
        // UIKeyInput.
        method(c"hasText", has_text as extern "C" fn(Id_, Sel) -> BOOL),
        method(c"insertText:", insert_text as Void1),
        method(c"deleteBackward", delete_backward as extern "C" fn(Id_, Sel)),
        // UITextInput.
        method(c"textInRange:", text_in_range as Obj1),
        method(c"replaceRange:withText:", replace_range as extern "C" fn(Id_, Sel, Id_, Id_)),
        method(c"selectedTextRange", selected_text_range as Obj0),
        method(c"setSelectedTextRange:", set_selected_text_range as Void1),
        method(c"markedTextRange", marked_text_range as Obj0),
        method(c"markedTextStyle", nothing as Obj0),
        method(c"setMarkedTextStyle:", ignore as Void1),
        method(c"setMarkedText:selectedRange:", set_marked_text as extern "C" fn(Id_, Sel, Id_, NSRange)),
        method(c"unmarkText", unmark_text as extern "C" fn(Id_, Sel)),
        method(c"beginningOfDocument", beginning as Obj0),
        method(c"endOfDocument", end as Obj0),
        method(
            c"textRangeFromPosition:toPosition:",
            range_between as extern "C" fn(Id_, Sel, Id_, Id_) -> Id_,
        ),
        method(c"positionFromPosition:offset:", moved as extern "C" fn(Id_, Sel, Id_, isize) -> Id_),
        method(
            c"positionFromPosition:inDirection:offset:",
            moved_in as extern "C" fn(Id_, Sel, Id_, isize, isize) -> Id_,
        ),
        method(c"comparePosition:toPosition:", compare as extern "C" fn(Id_, Sel, Id_, Id_) -> isize),
        method(c"offsetFromPosition:toPosition:", distance as extern "C" fn(Id_, Sel, Id_, Id_) -> isize),
        method(c"inputDelegate", input_delegate as Obj0),
        method(c"setInputDelegate:", set_input_delegate as Void1),
        method(c"tokenizer", tokenizer as Obj0),
        method(
            c"positionWithinRange:farthestInDirection:",
            farthest as extern "C" fn(Id_, Sel, Id_, isize) -> Id_,
        ),
        method(
            c"characterRangeByExtendingPosition:inDirection:",
            extending as extern "C" fn(Id_, Sel, Id_, isize) -> Id_,
        ),
        method(
            c"baseWritingDirectionForPosition:inDirection:",
            writing_direction as extern "C" fn(Id_, Sel, Id_, isize) -> isize,
        ),
        method(
            c"setBaseWritingDirection:forRange:",
            set_writing_direction as extern "C" fn(Id_, Sel, isize, Id_),
        ),
        method(c"firstRectForRange:", first_rect as extern "C" fn(Id_, Sel, Id_) -> NSRect),
        method(c"caretRectForPosition:", caret_rect as extern "C" fn(Id_, Sel, Id_) -> NSRect),
        method(c"selectionRectsForRange:", selection_rects as Obj1),
        method(c"closestPositionToPoint:", closest as extern "C" fn(Id_, Sel, NSPoint) -> Id_),
        method(
            c"closestPositionToPoint:withinRange:",
            closest_within as extern "C" fn(Id_, Sel, NSPoint, Id_) -> Id_,
        ),
        method(c"characterRangeAtPoint:", range_at as extern "C" fn(Id_, Sel, NSPoint) -> Id_),
        // UITextInputTraits.
        method(c"keyboardType", keyboard_type as Int0),
        method(c"autocorrectionType", autocorrection_type as Int0),
        method(c"autocapitalizationType", autocapitalization_type as Int0),
        method(c"spellCheckingType", spell_checking_type as Int0),
        method(c"returnKeyType", return_key_type as Int0),
        method(c"isSecureTextEntry", secure_text_entry as extern "C" fn(Id_, Sel) -> BOOL),
        method(c"textContentType", text_content_type as Obj0),
        // UIResponderStandardEditActions: the keyboard shortcuts and the
        // edit menu (schema/03 C13).
        method(c"cut:", cut as Void1),
        method(c"copy:", copy as Void1),
        // UIPasteConfigurationSupporting: UIKit's own `paste:` hands the
        // items the user pasted, which the app may read then.
        method(c"pasteItemProviders:", paste_items as Void1),
        method(c"canPasteItemProviders:", can_paste as extern "C" fn(Id_, Sel, Id_) -> BOOL),
        method(c"desenPasted:", desen_pasted as Void1),
        method(c"selectAll:", select_all as Void1),
    ]
}

/// A clipboard command (09 §4.4 item 6); a paste carries the text the
/// user pasted.
fn clipboard(command: ClipboardCommand, text: Option<String>) -> InputKind {
    InputKind::Clipboard(ClipboardInput { command, text, files: Vec::new() })
}

extern "C" fn cut(this: Id_, _cmd: Sel, _sender: Id_) {
    autoreleasepool(|| send_inputs(this, vec![clipboard(ClipboardCommand::Cut, None)]))
}

extern "C" fn copy(this: Id_, _cmd: Sel, _sender: Id_) {
    autoreleasepool(|| send_inputs(this, vec![clipboard(ClipboardCommand::Copy, None)]))
}

/// The items the user pasted. The app may read them, and only them, now
/// (iOS 16 asks before any other read): the first one that is text loads
/// in the background and comes back to the main thread as
/// `desenPasted:`, for the focus that pasted. Without text the paste goes
/// with none.
extern "C" fn paste_items(this: Id_, _cmd: Sel, items: Id_) {
    autoreleasepool(|| {
        if closing(this) {
            return;
        }
        #[cfg(feature = "native-tests")]
        super::observation::paste(this, super::observation::Paste::Requested);
        let Ok(string) = ClassRef::get(c"NSString") else { return };
        // 0 is no text input; a focus is its ticket plus one.
        let focus = with_text(this, |t| t.ticket()).flatten().map_or(0, |t| t.0 as usize + 1);
        // SAFETY: `items` is the NSArray of NSItemProviders UIKit passes;
        // `-canLoadObjectOfClass:` takes a Class and returns BOOL;
        // `-loadObjectOfClass:completionHandler:` takes (Class, block) and
        // returns a +0 NSProgress; the block keeps the view alive.
        unsafe {
            let count: usize = if items.is_null() { 0 } else { send(items, sel!(c"count"), ()) };
            for index in 0..count {
                let provider: Id_ = send(items, sel!(c"objectAtIndex:"), (index,));
                if bool_of(send::<_, BOOL>(provider, sel!(c"canLoadObjectOfClass:"), (string.as_object(),))) {
                    block::with_completion(this, focus, pasted, |done| {
                        let _: Id_ = send(
                            provider,
                            sel!(c"loadObjectOfClass:completionHandler:"),
                            (string.as_object(), done),
                        );
                    });
                    return;
                }
            }
        }
        #[cfg(feature = "native-tests")]
        super::observation::paste(this, super::observation::Paste::Empty);
        send_inputs(this, vec![clipboard(ClipboardCommand::Paste, None)]);
    })
}

/// The pasted text loaded, on a background queue: the main thread gets
/// `[focus, text or NSNull]`. `performSelectorOnMainThread:` keeps the
/// view and the array alive until then.
extern "C" fn pasted(view: Id_, focus: usize, text: Id_, _error: Id_) {
    let (Ok(number), Ok(null)) = (ClassRef::get(c"NSNumber"), ClassRef::get(c"NSNull")) else { return };
    // SAFETY: the block keeps `view` alive for this call; NSNumber, NSNull,
    // NSArray and `-performSelectorOnMainThread:withObject:waitUntilDone:`
    // are safe on any thread; `+numberWithUnsignedLong:` and `+null` are
    // +0.
    unsafe {
        let focus: Id_ = send(number.as_object(), sel!(c"numberWithUnsignedLong:"), (focus,));
        let text = if text.is_null() { send(null.as_object(), sel!(c"null"), ()) } else { text };
        let Ok(message) = NSArray::of(&[focus, text]) else { return };
        send::<_, ()>(
            view,
            sel!(c"performSelectorOnMainThread:withObject:waitUntilDone:"),
            (sel!(c"desenPasted:"), message.as_object(), NO),
        );
    }
}

/// A paste's text on the main thread: it goes to the core only while the
/// focus that pasted is still the open one (a close, or another `open`,
/// since then drops it); the core decides what the paste does there.
/// Inputs sent while the text loaded may move the focus: a tick runs them
/// and applies the session they bring before the focus is compared.
extern "C" fn desen_pasted(this: Id_, _cmd: Sel, message: Id_) {
    autoreleasepool(|| {
        if closing(this) {
            return;
        }
        #[cfg(feature = "native-tests")]
        super::observation::paste(this, super::observation::Paste::Arrived);
        if let Some(state) = state_of(this) {
            super::view::tick_now(state);
        }
        let Ok(string) = ClassRef::get(c"NSString") else { return };
        // SAFETY: `message` is the two-element NSArray `pasted` made;
        // `-unsignedLongValue` returns NSUInteger; `-isKindOfClass:` BOOL.
        let (focus, text) = unsafe {
            let focus: Id_ = send(message, sel!(c"objectAtIndex:"), (0usize,));
            let text: Id_ = send(message, sel!(c"objectAtIndex:"), (1usize,));
            let focus: usize = send(focus, sel!(c"unsignedLongValue"), ());
            let is_text = bool_of(send::<_, BOOL>(text, sel!(c"isKindOfClass:"), (string.as_object(),)));
            (focus, is_text.then(|| self::string(text)))
        };
        let current = with_text(this, |t| {
            (t.ticket(), focus.checked_sub(1).is_some_and(|g| t.redeems(Ticket(g as u64))))
        });
        let still = match (focus, current) {
            (0, Some((None, _))) => true,
            (_, Some((_, redeemed))) => redeemed && focus != 0,
            _ => false,
        };
        if still {
            #[cfg(feature = "native-tests")]
            super::observation::paste(this, super::observation::Paste::Accepted);
            send_inputs(this, vec![clipboard(ClipboardCommand::Paste, text)]);
        } else {
            #[cfg(feature = "native-tests")]
            super::observation::paste(this, super::observation::Paste::Refused);
            report("a paste for a focus that has gone is dropped");
        }
    })
}

extern "C" fn can_paste(_this: Id_, _cmd: Sel, _items: Id_) -> BOOL {
    YES
}

/// Accepts pasted plain text (`UIPasteConfiguration`), so that UIKit's
/// `paste:` reaches [`paste_items`].
///
/// # Safety
/// `view` is a live view; main thread.
pub(super) unsafe fn accept_paste(view: Id_) -> Result<(), Error> {
    let cls = ClassRef::get(c"UIPasteConfiguration")?;
    let types = NSArray::of(&[NSString::new("public.plain-text")?.as_ptr().cast()])?;
    // SAFETY: `+alloc` is +1; `-initWithAcceptableTypeIdentifiers:` takes
    // an NSArray of UTI strings and returns +1 or nil; `-setPasteConfiguration:`
    // copies or retains it.
    unsafe {
        let raw: Id_ = send(cls.as_object(), sel!(c"alloc"), ());
        let config = Id::<Object>::from_owned(send(
            raw,
            sel!(c"initWithAcceptableTypeIdentifiers:"),
            (types.as_object(),),
        ))
        .ok_or(Error::Nil("-[UIPasteConfiguration initWithAcceptableTypeIdentifiers:]"))?;
        send::<_, ()>(view, sel!(c"setPasteConfiguration:"), (config.as_ptr(),));
    }
    Ok(())
}

extern "C" fn select_all(this: Id_, _cmd: Sel, _sender: Id_) {
    autoreleasepool(|| send_inputs(this, vec![InputKind::SelectAll { token: None }]))
}

/// The edit menu's Select All: `select-all` with the chosen menu's core
/// token (09 §4.4 item 7).
pub(super) fn menu_select_all(view: Id_, token: u64) {
    autoreleasepool(|| send_inputs(view, vec![InputKind::SelectAll { token: Some(token) }]))
}

/// Whether the view closed: its text input takes nothing more.
fn closing(this: Id_) -> bool {
    state_of(this).is_none_or(|state| state.driver.is_closing())
}

/// The client behind the view, briefly borrowed; none once the view
/// closed, so nothing the input system calls changes it after its close.
fn with_text<R>(this: Id_, f: impl FnOnce(&mut TextInputClient) -> R) -> Option<R> {
    let state = state_of(this)?;
    if state.driver.is_closing() {
        return None;
    }
    let mut text = state.text.try_borrow_mut().ok()?;
    Some(f(&mut text))
}

/// Sends what a call made to the core; nothing once the view closed.
fn send_inputs(this: Id_, inputs: Vec<InputKind>) {
    let Some(state) = state_of(this) else { return };
    if inputs.is_empty() || state.driver.is_closing() {
        return;
    }
    for input in inputs {
        state.driver.push(Pending::Input(input));
    }
    super::view::after_messages(state);
}

/// The software keyboard's Return, and a hardware keyboard's: always the
/// `key` input Enter (09 §6.3); during a composition the input method's
/// `insertText:` ends it instead.
fn enter() -> Vec<InputKind> {
    let key = |kind| KeyInput {
        kind,
        key: "Enter".into(),
        physical: "Enter".into(),
        text: None,
        repeat: false,
        modifiers: Modifiers::default(),
        clipboard: None,
    };
    vec![InputKind::Key(key(KeyPhase::Down)), InputKind::Key(key(KeyPhase::Up))]
}

extern "C" fn has_text(this: Id_, _cmd: Sel) -> BOOL {
    if with_text(this, |t| t.len16() > 0) == Some(true) { YES } else { NO }
}

extern "C" fn insert_text(this: Id_, _cmd: Sel, text: Id_) {
    autoreleasepool(|| {
        let text = string(text);
        let inputs = with_text(this, |t| {
            if text == "\n" && t.marked_range().is_none() { enter() } else { t.insert_text(&text, None) }
        });
        send_inputs(this, inputs.unwrap_or_default());
    })
}

extern "C" fn delete_backward(this: Id_, _cmd: Sel) {
    autoreleasepool(|| {
        let inputs = with_text(this, TextInputClient::delete_backward);
        send_inputs(this, inputs.unwrap_or_default());
    })
}

extern "C" fn text_in_range(this: Id_, _cmd: Sel, r: Id_) -> Id_ {
    let Some(r) = range_of(r) else { return nil() };
    with_text(this, |t| t.substring(r)).flatten().map_or_else(nil, |(text, _)| ns_string(&text))
}

extern "C" fn replace_range(this: Id_, _cmd: Sel, r: Id_, text: Id_) {
    autoreleasepool(|| {
        let Some(r) = range_of(r) else { return };
        let text = string(text);
        let inputs = with_text(this, |t| t.insert_text(&text, Some(r)));
        send_inputs(this, inputs.unwrap_or_default());
    })
}

extern "C" fn selected_text_range(this: Id_, _cmd: Sel) -> Id_ {
    with_text(this, |t| t.selected_range()).flatten().map_or_else(nil, range)
}

extern "C" fn set_selected_text_range(this: Id_, _cmd: Sel, r: Id_) {
    autoreleasepool(|| {
        let Some(r) = range_of(r) else { return };
        let inputs = with_text(this, |t| t.select(r));
        send_inputs(this, inputs.unwrap_or_default());
    })
}

extern "C" fn marked_text_range(this: Id_, _cmd: Sel) -> Id_ {
    with_text(this, |t| t.marked_range()).flatten().map_or_else(nil, range)
}

extern "C" fn nothing(_this: Id_, _cmd: Sel) -> Id_ {
    nil()
}

extern "C" fn ignore(_this: Id_, _cmd: Sel, _value: Id_) {}

extern "C" fn set_marked_text(this: Id_, _cmd: Sel, text: Id_, selected: NSRange) {
    autoreleasepool(|| {
        let text = string(text);
        let selected = Range16::new(selected.location, selected.location.saturating_add(selected.length));
        let inputs = with_text(this, |t| t.set_marked_text(&text, selected, None));
        send_inputs(this, inputs.unwrap_or_default());
    })
}

extern "C" fn unmark_text(this: Id_, _cmd: Sel) {
    autoreleasepool(|| {
        let inputs = with_text(this, TextInputClient::unmark_text);
        send_inputs(this, inputs.unwrap_or_default());
    })
}

fn length(this: Id_) -> usize {
    with_text(this, |t| t.len16()).unwrap_or(0)
}

extern "C" fn beginning(_this: Id_, _cmd: Sel) -> Id_ {
    position(0)
}

extern "C" fn end(this: Id_, _cmd: Sel) -> Id_ {
    position(length(this))
}

extern "C" fn range_between(_this: Id_, _cmd: Sel, from: Id_, to: Id_) -> Id_ {
    match (offset_of(from), offset_of(to)) {
        (Some(a), Some(b)) => range(Range16::new(a, b)),
        _ => nil(),
    }
}

/// The position `by` units from `at`, or nil outside the document.
fn step(this: Id_, at: Id_, by: isize) -> Id_ {
    let Some(at) = offset_of(at) else { return nil() };
    match at.checked_add_signed(by) {
        Some(to) if to <= length(this) => position(to),
        _ => nil(),
    }
}

extern "C" fn moved(this: Id_, _cmd: Sel, at: Id_, offset: isize) -> Id_ {
    step(this, at, offset)
}

extern "C" fn moved_in(this: Id_, _cmd: Sel, at: Id_, direction: isize, offset: isize) -> Id_ {
    step(this, at, if later(direction) { offset } else { offset.saturating_neg() })
}

extern "C" fn compare(_this: Id_, _cmd: Sel, a: Id_, b: Id_) -> isize {
    match offset_of(a).zip(offset_of(b)).map(|(a, b)| a.cmp(&b)) {
        Some(std::cmp::Ordering::Less) => ASCENDING,
        Some(std::cmp::Ordering::Greater) => DESCENDING,
        _ => SAME,
    }
}

extern "C" fn distance(_this: Id_, _cmd: Sel, from: Id_, to: Id_) -> isize {
    match (offset_of(from), offset_of(to)) {
        (Some(a), Some(b)) => b as isize - a as isize,
        _ => 0,
    }
}

extern "C" fn input_delegate(this: Id_, _cmd: Sel) -> Id_ {
    state_of(this).map_or_else(nil, |s| s.input_delegate.get())
}

/// UIKit's input delegate is not retained: UIKit sets it to nil before
/// it goes.
extern "C" fn set_input_delegate(this: Id_, _cmd: Sel, delegate: Id_) {
    if let Some(state) = state_of(this) {
        state.input_delegate.set(delegate);
    }
}

extern "C" fn tokenizer(this: Id_, _cmd: Sel) -> Id_ {
    let Some(state) = state_of(this) else { return nil() };
    if let Some(tokenizer) = state.tokenizer.borrow().as_ref() {
        return tokenizer.as_ptr();
    }
    let Ok(cls) = ClassRef::get(c"UITextInputStringTokenizer") else { return nil() };
    // SAFETY: `+alloc` is +1; `-initWithTextInput:` takes the view (a
    // UIResponder<UITextInput>) and returns +1 or nil; the state keeps it.
    let made = unsafe {
        let raw: Id_ = send(cls.as_object(), sel!(c"alloc"), ());
        Id::<Object>::from_owned(send(raw, sel!(c"initWithTextInput:"), (this,)))
    };
    let pointer = made.as_ref().map_or_else(nil, Id::as_ptr);
    *state.tokenizer.borrow_mut() = made;
    pointer
}

extern "C" fn farthest(_this: Id_, _cmd: Sel, r: Id_, direction: isize) -> Id_ {
    range_of(r).map_or_else(nil, |r| position(if later(direction) { r.end } else { r.start }))
}

extern "C" fn extending(this: Id_, _cmd: Sel, at: Id_, direction: isize) -> Id_ {
    let Some(at) = offset_of(at) else { return nil() };
    if later(direction) {
        range(Range16::new(at, (at + 1).min(length(this))))
    } else {
        range(Range16::new(at.saturating_sub(1), at))
    }
}

extern "C" fn writing_direction(_this: Id_, _cmd: Sel, _at: Id_, _direction: isize) -> isize {
    WRITING_NATURAL
}

extern "C" fn set_writing_direction(_this: Id_, _cmd: Sel, _direction: isize, _range: Id_) {}

/// The caret box the core sent, in the view's points: the input system
/// places its windows and the keyboard by it (09 §6.1 item 4).
fn caret(this: Id_) -> NSRect {
    with_text(this, |t| t.caret()).flatten().map_or(NSRect::new(0.0, 0.0, 0.0, 0.0), |c| {
        NSRect::new(c.x.into(), c.y.into(), c.width.into(), c.height.into())
    })
}

extern "C" fn first_rect(this: Id_, _cmd: Sel, _range: Id_) -> NSRect {
    caret(this)
}

extern "C" fn caret_rect(this: Id_, _cmd: Sel, _at: Id_) -> NSRect {
    caret(this)
}

/// The core paints the selection: no rectangles for UIKit to draw.
extern "C" fn selection_rects(_this: Id_, _cmd: Sel, _range: Id_) -> Id_ {
    NSArray::of(&[]).map_or_else(|_| nil(), |a| a.autorelease().cast())
}

/// The core places the caret by touch itself; UIKit is told the caret.
extern "C" fn closest(this: Id_, _cmd: Sel, _point: NSPoint) -> Id_ {
    with_text(this, |t| t.selected_range()).flatten().map_or_else(nil, |r| position(r.end))
}

extern "C" fn closest_within(_this: Id_, _cmd: Sel, _point: NSPoint, r: Id_) -> Id_ {
    range_of(r).map_or_else(nil, |r| position(r.start))
}

extern "C" fn range_at(this: Id_, _cmd: Sel, _point: NSPoint) -> Id_ {
    with_text(this, |t| t.selected_range()).flatten().map_or_else(nil, range)
}

/// The traits of the open session; UIKit's defaults without one.
fn traits(this: Id_) -> Option<Traits> {
    with_text(this, |t| t.session().map(keyboard::traits)).flatten()
}

extern "C" fn keyboard_type(this: Id_, _cmd: Sel) -> isize {
    traits(this).map_or(0, |t| t.keyboard)
}

extern "C" fn autocorrection_type(this: Id_, _cmd: Sel) -> isize {
    traits(this).map_or(0, |t| t.autocorrection)
}

extern "C" fn autocapitalization_type(this: Id_, _cmd: Sel) -> isize {
    traits(this).map_or(2, |t| t.autocapitalization)
}

extern "C" fn spell_checking_type(this: Id_, _cmd: Sel) -> isize {
    traits(this).map_or(0, |t| t.spell_checking)
}

extern "C" fn return_key_type(this: Id_, _cmd: Sel) -> isize {
    traits(this).map_or(0, |t| t.return_key)
}

extern "C" fn secure_text_entry(this: Id_, _cmd: Sel) -> BOOL {
    if traits(this).is_some_and(|t| t.secure) { YES } else { NO }
}

extern "C" fn text_content_type(this: Id_, _cmd: Sel) -> Id_ {
    let Some(content) = traits(this).and_then(|t| t.content) else { return nil() };
    // SAFETY: the content types are immutable global NSStrings.
    unsafe {
        match content {
            Content::Name => ffi::UITextContentTypeName,
            Content::GivenName => ffi::UITextContentTypeGivenName,
            Content::FamilyName => ffi::UITextContentTypeFamilyName,
            Content::EmailAddress => ffi::UITextContentTypeEmailAddress,
            Content::Username => ffi::UITextContentTypeUsername,
            Content::Password => ffi::UITextContentTypePassword,
            Content::NewPassword => ffi::UITextContentTypeNewPassword,
            Content::OneTimeCode => ffi::UITextContentTypeOneTimeCode,
            Content::TelephoneNumber => ffi::UITextContentTypeTelephoneNumber,
            Content::OrganizationName => ffi::UITextContentTypeOrganizationName,
            Content::FullStreetAddress => ffi::UITextContentTypeFullStreetAddress,
            Content::PostalCode => ffi::UITextContentTypePostalCode,
            Content::AddressCity => ffi::UITextContentTypeAddressCity,
            Content::CountryName => ffi::UITextContentTypeCountryName,
            Content::Url => ffi::UITextContentTypeURL,
            Content::Birthdate => ffi::UITextContentTypeBirthdate,
        }
    }
}

/// What UIKit's input delegate heard before a change: which delegate, and
/// which of its will calls went, so that only that delegate hears the
/// matching did calls, and only those.
#[derive(Clone, Copy)]
pub(super) struct Heard {
    /// Compared with the delegate set when a did call is due; never sent
    /// to on its own.
    delegate: Id_,
    text: bool,
    selection: bool,
}

/// Before the client takes the core's session: UIKit's input delegate
/// hears what is about to change while the document it reads is still
/// the one before, as its will calls expect. What it heard, if anything.
///
/// # Safety
/// `this` is the live view `state` belongs to; main thread; no borrow of
/// the client is held.
pub(super) unsafe fn will_change(this: Id_, state: &ViewState, change: Change) -> Option<Heard> {
    let mut heard = Heard { delegate: state.input_delegate.get(), text: false, selection: false };
    // SAFETY: as the caller vouches.
    heard.selection =
        change.selection && unsafe { tell(this, state, heard.delegate, c"selectionWillChange:") };
    // SAFETY: as above.
    heard.text = change.text && unsafe { tell(this, state, heard.delegate, c"textWillChange:") };
    (heard.selection || heard.text).then_some(heard)
}

/// After the client took the session: the delegate that heard the will
/// calls hears the matching did calls. A delegate UIKit set meanwhile
/// reads the document itself.
///
/// # Safety
/// `this` is the live view `state` belongs to; main thread; no borrow of
/// the client is held.
pub(super) unsafe fn did_change(this: Id_, state: &ViewState, heard: Option<Heard>) {
    let Some(heard) = heard else { return };
    // SAFETY: as the caller vouches.
    unsafe {
        if heard.text {
            tell(this, state, heard.delegate, c"textDidChange:");
        }
        if heard.selection {
            tell(this, state, heard.delegate, c"selectionDidChange:");
        }
    }
}

/// One call of UIKit's input delegate about the text input: only to
/// `delegate` while it is the one set, read anew before each call, and
/// never once the view is closing. Whether the call went.
///
/// # Safety
/// `this` is the live view `state` belongs to; main thread; no borrow of
/// the client is held.
unsafe fn tell(this: Id_, state: &ViewState, delegate: Id_, call: &CStr) -> bool {
    if delegate.is_null() || state.input_delegate.get() != delegate || state.driver.is_closing() {
        return false;
    }
    // SAFETY: UIKit's input delegate is live while it is set; each of its
    // calls takes the text input.
    unsafe { send::<_, ()>(delegate, Sel::register(call), (this,)) };
    true
}

/// After the core's session (09 §6.1): an editable session makes the view
/// the first responder, so the keyboard shows; a closed or read-only one
/// lets it go. Traits that changed reload the keyboard. The input
/// delegate already heard of the change of the text or the selection,
/// before and after it ([`will_change`], [`did_change`]); a delegate set
/// as the view becomes the first responder reads the document itself.
///
/// # Safety
/// `this` is the live view `state` belongs to; main thread.
pub(super) unsafe fn applied(this: Id_, state: &ViewState, session: &TextInputSession, applied: Applied) {
    let edits = session.phase != TextInputPhase::Close && session.editable && !session.readonly;
    let traits = (session.phase != TextInputPhase::Close).then(|| keyboard::traits(session));
    // SAFETY: as the caller vouches.
    unsafe { platform(this, state, edits, traits, applied) }
}

/// The view closes: the session ends as at the core's `Close`, its press
/// with it, and the keyboard goes. The view is closing, so the input
/// delegate hears nothing new. False while the text input is borrowed:
/// then nothing is closed, and the caller reports that as a failure.
///
/// # Safety
/// `this` is the live view `state` belongs to; main thread.
pub(super) unsafe fn closed(this: Id_, state: &ViewState) -> bool {
    let Ok(mut text) = state.text.try_borrow_mut() else { return false };
    let applied = text.end();
    drop(text);
    // SAFETY: as the caller vouches.
    unsafe { platform(this, state, false, None, applied) };
    true
}

/// UIKit's half of an applied session, with no borrow held: the first
/// responder and the keyboard.
///
/// # Safety
/// `this` is the live view `state` belongs to; main thread.
unsafe fn platform(this: Id_, state: &ViewState, edits: bool, traits: Option<Traits>, applied: Applied) {
    let traits_changed = state.traits.replace(traits) != traits;
    // SAFETY: the caller vouches for the view. `-isFirstResponder`
    // returns BOOL; the responder calls take nothing and return BOOL;
    // `-reloadInputViews` takes nothing.
    unsafe {
        let first: bool = bool_of(send::<_, BOOL>(this, sel!(c"isFirstResponder"), ()));
        if edits && !first {
            send::<_, BOOL>(this, sel!(c"becomeFirstResponder"), ());
        } else if !edits && first {
            send::<_, BOOL>(this, sel!(c"resignFirstResponder"), ());
        } else if edits && (traits_changed || applied.context_changed) {
            send::<_, ()>(this, sel!(c"reloadInputViews"), ());
        }
    }
}

/// The view's text input checked against UIKit's protocols: every method
/// has the encoding `UITextInput`, `UIKeyInput` or `UITextInputTraits`
/// declares. For the smoke run, where UIKit is loaded.
pub fn check_methods() -> Result<(), String> {
    use super::objc::{protocol_method_types, strip_offsets};
    const PROTOCOLS: [&CStr; 5] = [
        c"UITextInput",
        c"UIKeyInput",
        c"UITextInputTraits",
        c"UIResponderStandardEditActions",
        c"UIPasteConfigurationSupporting",
    ];
    for m in methods().into_iter().filter(|m| !m.sel.to_bytes().starts_with(b"desen")) {
        let expected = PROTOCOLS
            .iter()
            .flat_map(|p| [(p, true), (p, false)])
            .find_map(|(p, required)| protocol_method_types(p, m.sel, required))
            .ok_or_else(|| format!("no protocol declares {:?}", m.sel))?;
        if m.types != strip_offsets(&expected) {
            return Err(format!("{:?} is {} where its protocol has {expected}", m.sel, m.types));
        }
    }
    Ok(())
}
