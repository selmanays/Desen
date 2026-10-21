//! The core's edit menu in UIKit (09 §5.10 item 4): a
//! `UIEditMenuInteraction` on the view, presented or dismissed once after a
//! tick's requests, or after a dismissal a newer menu waited for
//! ([`crate::edit_menu`]), showing the core's `commands` in order with no
//! platform suggestions (09:473).
//!
//! Lifetime: the interaction's delegate is a small `DesenEditMenuLink`
//! that points at the view without retaining it; the action and completion
//! blocks keep only the link. So nothing keeps the view: no view →
//! interaction → menu → action → view cycle. The view's state lets go of
//! the link and the interaction it owns at `close`, after
//! `removeInteraction:`. The link's pointer is cleared before the view's
//! state can be freed (in `close` and `dealloc`), and
//! every callback holds a retain of the view while it runs, so a release
//! during a UIKit call cannot free the state under it. No `RefCell` guard
//! is held across a call into UIKit; everything runs on the main thread.
//!
//! An item's action reaches the core only while its menu's generation is
//! live; then it sends the view the responder action UIKit's own edit
//! command would (`cut:`, `copy:`, `paste:`, `selectAll:`), so each command
//! goes the way it already goes, Paste through UIKit's paste and the
//! item providers.

use std::ffi::{CStr, c_void};
use std::sync::OnceLock;

use desen_frame::EditCommand;
use desen_shell_apple::platform::block;

use super::ffi::Object;
use super::foundation::{NSArray, NSString};
use super::objc::{
    ClassBuilder, ClassRef, Error, Id, MainThread, Message, NSPoint, NSRect, Sel, autoreleasepool,
    ivar_offset, method, nil, sel, send,
};
use super::view::{ViewState, state_of};
use crate::edit_menu::{self, Step};

type Id_ = *mut Object;

const VIEW_IVAR: &CStr = c"desenView";

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    /// The null rectangle: for `targetRectForConfiguration:`, the default
    /// empty rectangle at the source point.
    static CGRectNull: NSRect;
}

/// The interaction a view keeps and its delegate.
pub struct Bridge {
    link: Id<Object>,
    interaction: Id<Object>,
}

static LINK: OnceLock<Result<(ClassRef, isize), Error>> = OnceLock::new();

fn link_class() -> Result<(ClassRef, isize), Error> {
    LINK.get_or_init(register).clone()
}

fn register() -> Result<(ClassRef, isize), Error> {
    type Menu = extern "C" fn(Id_, Sel, Id_, Id_, Id_) -> Id_;
    type Target = extern "C" fn(Id_, Sel, Id_, Id_) -> NSRect;
    type Will = extern "C" fn(Id_, Sel, Id_, Id_, Id_);
    let mut builder = ClassBuilder::new(c"DesenEditMenuLink", ClassRef::get(c"NSObject")?)?;
    builder.add_ivar::<*mut c_void>(VIEW_IVAR)?;
    builder.add_protocol(c"UIEditMenuInteractionDelegate")?;
    for m in [
        method(c"editMenuInteraction:menuForConfiguration:suggestedActions:", menu_for as Menu),
        method(c"editMenuInteraction:targetRectForConfiguration:", target_rect as Target),
        method(c"editMenuInteraction:willPresentMenuForConfiguration:animator:", will_present as Will),
        method(c"editMenuInteraction:willDismissMenuForConfiguration:animator:", will_dismiss as Will),
    ] {
        // SAFETY: each IMP's Rust signature is the C signature of the
        // UIEditMenuInteractionDelegate method it names.
        unsafe { builder.add_method(&m)? };
    }
    let cls = builder.register();
    Ok((cls, ivar_offset(cls, VIEW_IVAR)?))
}

/// The link's view pointer slot.
fn slot(link: Id_) -> Option<*mut Id_> {
    let Some(Ok((_, offset))) = LINK.get() else { return None };
    // SAFETY: `link` is a live instance of our class; `offset` is its
    // pointer-sized ivar.
    Some(unsafe { link.cast::<u8>().offset(*offset).cast::<Id_>() })
}

/// The link's view, retained for the caller's callback; none once the view
/// ended.
fn pinned(link: Id_) -> Option<Id<Object>> {
    let slot = slot(link)?;
    // SAFETY: the slot holds NULL or the view, which clears it before its
    // state can be freed; main thread.
    let view = unsafe { slot.read() };
    // SAFETY: the view is live while the slot holds it.
    unsafe { Id::retain(view) }
}

/// A new interaction on `view`, whose delegate points at it.
///
/// # Safety
/// `view` is the live `DesenView` the bridge is made for, which clears the
/// link (through [`forget_view`]) before its state is freed.
pub unsafe fn attach(_mt: MainThread, view: Id_) -> Result<Bridge, Error> {
    let (cls, offset) = link_class()?;
    // SAFETY: `+alloc` is +1 and NSObject's `-init` returns it; zero-filled.
    let link = unsafe {
        let raw: Id_ = send(cls.as_object(), sel!(c"alloc"), ());
        Id::<Object>::from_owned(send(raw, sel!(c"init"), ()))
            .ok_or(Error::Nil("-[DesenEditMenuLink init]"))?
    };
    // SAFETY: the ivar is our pointer-sized slot of a live link.
    unsafe { link.as_ptr().cast::<u8>().offset(offset).cast::<Id_>().write(view) };
    let interaction_cls = match ClassRef::get(c"UIEditMenuInteraction") {
        Ok(cls) => cls,
        Err(e) => {
            forget(link.as_ptr());
            return Err(e);
        }
    };
    // SAFETY: `+alloc` is +1; `-initWithDelegate:` takes the delegate,
    // which it does not retain, and returns +1 or nil; `-addInteraction:`
    // takes the interaction and retains it.
    let interaction = unsafe {
        let raw: Id_ = send(interaction_cls.as_object(), sel!(c"alloc"), ());
        Id::<Object>::from_owned(send(raw, sel!(c"initWithDelegate:"), (link.as_ptr(),)))
    };
    let Some(interaction) = interaction else {
        forget(link.as_ptr());
        return Err(Error::Nil("-[UIEditMenuInteraction initWithDelegate:]"));
    };
    // SAFETY: the view is live; main thread.
    unsafe { send::<_, ()>(view, sel!(c"addInteraction:"), (interaction.as_ptr(),)) };
    Ok(Bridge { link, interaction })
}

/// Clears the link's pointer: no callback reaches the view after this.
fn forget(link: Id_) {
    if let Some(slot) = slot(link) {
        // SAFETY: our slot of a live link; main thread.
        unsafe { slot.write(nil()) };
    }
}

/// Before the view's state is freed: callbacks find no view.
pub fn forget_view(state: &ViewState) {
    if let Ok(bridge) = state.menu_bridge.try_borrow()
        && let Some(bridge) = bridge.as_ref()
    {
        forget(bridge.link.as_ptr());
    }
}

/// The view ended: the menu ends, UIKit dismisses it, and the interaction
/// leaves the view.
///
/// # Safety
/// `view` is the live view `state` belongs to; main thread.
pub unsafe fn close(view: Id_, state: &ViewState) {
    if let Ok(mut menu) = state.menu.try_borrow_mut() {
        menu.end();
    }
    forget_view(state);
    let Some(interaction) = retained(state) else { return };
    // SAFETY: the interaction is a live UIEditMenuInteraction on the live
    // view; `-dismissMenu` acts only if one is presented; main thread.
    unsafe {
        send::<_, ()>(interaction.as_ptr(), sel!(c"dismissMenu"), ());
        send::<_, ()>(view, sel!(c"removeInteraction:"), (interaction.as_ptr(),));
    }
    // The state lets go of the link and the interaction it owns at the
    // view's end rather than at its dealloc.
    let bridge = state.menu_bridge.try_borrow_mut().ok().and_then(|mut bridge| bridge.take());
    drop(bridge);
}

/// The interaction, retained for a call into UIKit, with no borrow left
/// behind.
fn retained(state: &ViewState) -> Option<Id<Object>> {
    let pointer = state.menu_bridge.try_borrow().ok()?.as_ref().map(|b| b.interaction.as_ptr())?;
    // SAFETY: the bridge keeps it alive while the view is open; `close`
    // takes the bridge only after its last call into UIKit; main thread.
    unsafe { Id::retain(pointer) }
}

/// After a tick's requests, or once a dismissal completed: presents or
/// dismisses once.
pub fn apply(state: &ViewState) {
    let step = match state.menu.try_borrow_mut() {
        Ok(mut menu) => menu.take(),
        Err(_) => None,
    };
    let Some(step) = step else { return };
    let Some(interaction) = retained(state) else { return };
    match step {
        Step::Present(menu) => {
            let Ok(number) = ClassRef::get(c"NSNumber") else { return };
            let Ok(configuration) = ClassRef::get(c"UIEditMenuConfiguration") else { return };
            let point = NSPoint { x: f64::from(menu.position.x), y: f64::from(menu.position.y) };
            // SAFETY: `+numberWithUnsignedLongLong:` is +0;
            // `+configurationWithIdentifier:sourcePoint:` takes
            // (id<NSCopying>, CGPoint) and is +0;
            // `-presentEditMenuWithConfiguration:` takes the configuration
            // and may call the delegate before it returns; no borrow is
            // held. Main thread, inside the tick's autorelease pool.
            unsafe {
                let id: Id_ =
                    send(number.as_object(), sel!(c"numberWithUnsignedLongLong:"), (menu.generation,));
                let config: Id_ = send(
                    configuration.as_object(),
                    sel!(c"configurationWithIdentifier:sourcePoint:"),
                    (id, point),
                );
                send::<_, ()>(interaction.as_ptr(), sel!(c"presentEditMenuWithConfiguration:"), (config,));
            }
        }
        // SAFETY: `-dismissMenu` acts only if a menu is presented.
        Step::Dismiss => unsafe { send::<_, ()>(interaction.as_ptr(), sel!(c"dismissMenu"), ()) },
    }
}

/// The generation a configuration names, from its identifier.
fn generation(configuration: Id_) -> Option<u64> {
    let number = ClassRef::get(c"NSNumber").ok()?;
    // SAFETY: `-identifier` returns +0 id<NSCopying>; `-isKindOfClass:`
    // BOOL; `-unsignedLongLongValue` on an NSNumber returns it.
    unsafe {
        let id: Id_ = send(configuration, sel!(c"identifier"), ());
        if id.is_null() || !super::objc::bool_of(send(id, sel!(c"isKindOfClass:"), (number.as_object(),))) {
            return None;
        }
        Some(send(id, sel!(c"unsignedLongLongValue"), ()))
    }
}

/// An empty menu, +0: UIKit shows nothing for it (nil would show the
/// system's default menu).
fn empty() -> Id_ {
    let Ok(array) = NSArray::of(&[]) else { return nil() };
    let Ok(menu) = ClassRef::get(c"UIMenu") else { return nil() };
    // SAFETY: `+menuWithChildren:` takes an NSArray and returns +0.
    unsafe { send(menu.as_object(), sel!(c"menuWithChildren:"), (array.as_object(),)) }
}

const COMMANDS: [EditCommand; 4] =
    [EditCommand::Cut, EditCommand::Copy, EditCommand::Paste, EditCommand::SelectAll];

/// One word for an action: its generation and command.
fn context(generation: u64, command: EditCommand) -> usize {
    let index = COMMANDS.iter().position(|&c| c == command).unwrap_or(3);
    ((generation as usize) << 2) | index
}

fn uncontext(context: usize) -> (u64, EditCommand) {
    ((context >> 2) as u64, COMMANDS[context & 3])
}

/// `editMenuInteraction:menuForConfiguration:suggestedActions:`: the
/// menu of the configuration's generation, built without a pool of our
/// own so its +0 objects live in UIKit's caller's pool when returned.
extern "C" fn menu_for(link: Id_, _cmd: Sel, _interaction: Id_, configuration: Id_, _suggested: Id_) -> Id_ {
    let Some(view) = pinned(link) else { return empty() };
    let Some(state) = state_of(view.as_ptr()) else { return empty() };
    let Some(generation) = generation(configuration) else { return empty() };
    let commands = state.menu.try_borrow().ok().and_then(|m| m.menu(generation).map(|m| m.commands.clone()));
    let Some(commands) = commands else { return empty() };
    let (Ok(action_cls), Ok(menu_cls)) = (ClassRef::get(c"UIAction"), ClassRef::get(c"UIMenu")) else {
        return empty();
    };
    let mut actions = Vec::new();
    for command in commands {
        let (title, _) = edit_menu::item(command);
        let Ok(title) = NSString::new(title) else { return empty() };
        // SAFETY: `+actionWithTitle:image:identifier:handler:` takes
        // (NSString, UIImage or nil, NSString or nil, block), copies the
        // block and returns +0; the block keeps the link.
        let action: Id_ = unsafe {
            block::with_handler(link, context(generation, command), act, |handler| {
                send(
                    action_cls.as_object(),
                    sel!(c"actionWithTitle:image:identifier:handler:"),
                    (title.as_object(), nil(), nil(), handler),
                )
            })
        };
        if action.is_null() {
            return empty();
        }
        actions.push(action);
    }
    let Ok(children) = NSArray::of(&actions) else { return empty() };
    // SAFETY: `+menuWithChildren:` takes the NSArray and returns +0.
    let menu: Id_ =
        unsafe { send(menu_cls.as_object(), sel!(c"menuWithChildren:"), (children.as_object(),)) };
    #[cfg(feature = "native-tests")]
    super::observation::menu_given(state, generation, menu);
    menu
}

/// `editMenuInteraction:targetRectForConfiguration:`: the anchor for a
/// callout, the null rectangle (at the source point) for a menu.
extern "C" fn target_rect(link: Id_, _cmd: Sel, _interaction: Id_, configuration: Id_) -> NSRect {
    // SAFETY: an immutable CoreGraphics constant.
    let null = unsafe { CGRectNull };
    let Some(view) = pinned(link) else { return null };
    let Some(state) = state_of(view.as_ptr()) else { return null };
    let Some(generation) = generation(configuration) else { return null };
    let target =
        state.menu.try_borrow().ok().and_then(|m| m.menu(generation).and_then(edit_menu::Menu::target));
    target.map_or(null, |r| {
        NSRect::new(f64::from(r.x), f64::from(r.y), f64::from(r.width), f64::from(r.height))
    })
}

/// `willPresent…`: UIKit presents the menu of the configuration's
/// generation, so a newer menu waits for it to go.
extern "C" fn will_present(link: Id_, _cmd: Sel, _interaction: Id_, configuration: Id_, _animator: Id_) {
    let Some(view) = pinned(link) else { return };
    let Some(state) = state_of(view.as_ptr()) else { return };
    let Some(generation) = generation(configuration) else { return };
    if let Ok(mut menu) = state.menu.try_borrow_mut() {
        menu.presented(generation);
    }
    #[cfg(feature = "native-tests")]
    super::observation::menu(state, super::observation::MenuEvent::Presented(generation));
}

/// `willDismiss…`: the start of the dismissal. The shown menu is no longer
/// read; its actions end only when the dismissal completes, so a chosen
/// action that UIKit runs around this time still reaches the core. With no
/// animator the dismissal is complete at once.
extern "C" fn will_dismiss(link: Id_, _cmd: Sel, _interaction: Id_, configuration: Id_, animator: Id_) {
    autoreleasepool(|| {
        let Some(view) = pinned(link) else { return };
        let Some(state) = state_of(view.as_ptr()) else { return };
        let Some(generation) = generation(configuration) else { return };
        if let Ok(mut menu) = state.menu.try_borrow_mut() {
            menu.dismissed(generation);
        }
        #[cfg(feature = "native-tests")]
        super::observation::menu(state, super::observation::MenuEvent::Dismissed(generation));
        if animator.is_null() {
            complete(state, generation);
            return;
        }
        // SAFETY: `-addCompletion:` of UIEditMenuInteractionAnimating takes
        // a `void (^)(void)` block and copies it; the block keeps the link.
        unsafe {
            block::with_done(link, generation as usize, dismissed, |done| {
                send::<_, ()>(animator, sel!(c"addCompletion:"), (done,));
            });
        }
    })
}

/// The dismissal of `context`'s generation completed.
extern "C" fn dismissed(link: *mut Object, context: usize) {
    if MainThread::get().is_err() {
        return;
    }
    let Some(view) = pinned(link) else { return };
    let Some(state) = state_of(view.as_ptr()) else { return };
    complete(state, context as u64);
}

/// The dismissal of `generation` is complete: its actions end, and a newer
/// menu that waited for it comes up, with no borrow held across UIKit.
fn complete(state: &ViewState, generation: u64) {
    if let Ok(mut menu) = state.menu.try_borrow_mut() {
        menu.dismissal_done(generation);
    }
    apply(state);
}

/// A chosen item: reaches the core only while its generation is live.
/// Select All carries that menu's token; the others are the responder
/// actions of their commands.
extern "C" fn act(link: *mut Object, context: usize, action: *mut Object) {
    if MainThread::get().is_err() {
        return;
    }
    autoreleasepool(|| {
        let Some(view) = pinned(link) else { return };
        let Some(state) = state_of(view.as_ptr()) else { return };
        let (generation, command) = uncontext(context);
        let chosen = state.menu.try_borrow().ok().and_then(|m| m.chosen(generation));
        #[cfg(feature = "native-tests")]
        super::observation::menu(
            state,
            super::observation::MenuEvent::Chose { generation, accepted: chosen.is_some() },
        );
        let Some(token) = chosen else { return };
        if command == EditCommand::SelectAll {
            super::text::menu_select_all(view.as_ptr(), token);
            return;
        }
        let (_, selector) = edit_menu::item(command);
        // SAFETY: the view answers its edit actions (`cut:`, `copy:`) and
        // inherits UIResponder's `paste:`; each takes the sender. No borrow
        // is held; the view is pinned.
        unsafe { send::<_, ()>(view.as_ptr(), Sel::register(selector), (action,)) };
    })
}

/// Whether `link` still points at a view, for the development checks.
#[cfg(feature = "native-tests")]
pub fn link_has_view(link: Id_) -> bool {
    // SAFETY: `link` is a live link kept by the caller; main thread.
    slot(link).is_some_and(|slot| unsafe { !slot.read().is_null() })
}

/// The view's link and interaction, for the development checks.
#[cfg(feature = "native-tests")]
pub fn parts_of(state: &ViewState) -> Option<(Id_, Id_)> {
    state.menu_bridge.try_borrow().ok()?.as_ref().map(|b| (b.link.as_ptr(), b.interaction.as_ptr()))
}
