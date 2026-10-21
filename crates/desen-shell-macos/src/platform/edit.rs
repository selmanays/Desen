//! Edit commands (09 §4.4 items 6–7, §5.10 item 4; schema/03 M4, C13,
//! P7): Cut, Copy and Paste are `clipboard` inputs, a paste with the
//! clipboard's text and files read at that moment, and Select All is
//! `select-all`. The Edit menu's items send the standard actions along
//! the responder chain to the view; the edit menu of a text input sends
//! them to the view straight, and its Select All names the menu's token
//! (09 §4.4 item 7). The Edit menu's Select All and ⌘A name none.
//!
//! The edit menu opens on an `edit-menu` request and closes on
//! `edit-menu-close`, or when a new request takes its place. AppKit shows
//! a menu in a tracking loop of its own, so it opens from the run loop,
//! never inside a tick.

use desen_frame::{ClipboardCommand, ClipboardInput, EditCommand, InputKind, Point};

use super::appkit::NSMenu;
use super::ffi::{self, BOOL, NO, Object, YES};
use super::foundation::NSArray;
use super::menu;
use super::objc::{
    ClassRef, Id, MainThread, Message, Method, NSPoint, Sel, autoreleasepool, method, nil, sel, send,
};
use super::view::{Pending, ViewState, after_messages, state_of};
use crate::runtime::report;

type Id_ = *mut Object;

/// The actions `DesenView` answers.
pub fn methods() -> Vec<Method> {
    type Action = extern "C" fn(Id_, Sel, Id_);
    vec![
        method(c"cut:", cut as Action),
        method(c"copy:", copy as Action),
        method(c"paste:", paste as Action),
        method(c"selectAll:", select_all as Action),
        method(c"desenMenuSelectAll:", menu_select_all as Action),
        method(c"validateMenuItem:", validate_menu_item as extern "C" fn(Id_, Sel, Id_) -> BOOL),
        method(c"desenShowEditMenu:", show_edit_menu as Action),
    ]
}

/// The text's edit menu: the request waiting to be shown, the menu that
/// shows and that menu's core token.
#[derive(Default)]
pub struct EditMenu {
    request: Option<(Point, Vec<EditCommand>, u64)>,
    open: Option<Id<NSMenu>>,
    token: Option<u64>,
}

/// What the edit menu did, for a smoke run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuEvent {
    Shown(Vec<EditCommand>),
    /// It closed; whether an item was chosen.
    Closed(bool),
}

impl EditMenu {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
}

/// An `edit-menu` request: it replaces a menu that shows, and shows from
/// the run loop.
pub fn request(state: &ViewState, position: Point, commands: Vec<EditCommand>, token: u64) {
    let open = {
        let mut menu = state.edit_menu.borrow_mut();
        menu.request = Some((position, commands, token));
        menu.open.clone()
    };
    if let Some(open) = open {
        open.cancel_tracking();
    }
    schedule(state.view);
}

/// `edit-menu-close`: the target went away or lost focus.
pub fn close(state: &ViewState) {
    let open = {
        let mut menu = state.edit_menu.borrow_mut();
        menu.request = None;
        menu.token = None;
        menu.open.clone()
    };
    cancel_scheduled(state.view);
    if let Some(open) = open {
        open.cancel_tracking();
    }
}

/// `desenShowEditMenu:` on the next pass of the run loop, in any mode.
fn schedule(view: Id_) {
    cancel_scheduled(view);
    // SAFETY: an immutable global string Foundation sets before our code
    // runs.
    let common = unsafe { ffi::NSRunLoopCommonModes };
    let Ok(modes) = NSArray::of(&[common]) else { return };
    // SAFETY: `-performSelector:withObject:afterDelay:inModes:` takes (SEL,
    // id, NSTimeInterval, NSArray *) and retains the view until it runs
    // or is cancelled; `desenShowEditMenu:` takes one object.
    unsafe {
        send::<_, ()>(
            view,
            sel!(c"performSelector:withObject:afterDelay:inModes:"),
            (sel!(c"desenShowEditMenu:"), nil(), 0.0f64, modes.as_object()),
        )
    }
}

fn cancel_scheduled(view: Id_) {
    let Ok(cls) = ClassRef::get(c"NSObject") else { return };
    // SAFETY: `+cancelPreviousPerformRequestsWithTarget:selector:object:`
    // takes (id, SEL, id nullable).
    unsafe {
        send::<_, ()>(
            cls.as_object(),
            sel!(c"cancelPreviousPerformRequestsWithTarget:selector:object:"),
            (view, sel!(c"desenShowEditMenu:"), nil()),
        )
    }
}

/// Shows the waiting request's menu at its position and returns once it
/// closed. A menu still closing goes first.
extern "C" fn show_edit_menu(this: Id_, _cmd: Sel, _object: Id_) {
    autoreleasepool(|| {
        let Some(state) = state_of(this) else { return };
        if state.edit_menu.borrow().is_open() {
            schedule(this);
            return;
        }
        let Some((position, commands, token)) = state.edit_menu.borrow_mut().request.take() else { return };
        let Ok(mt) = MainThread::get() else { return };
        let shown = match menu::edit_menu_for(mt, &commands, this) {
            Ok(shown) => shown,
            Err(e) => return report(&format!("cannot make the edit menu: {e}")),
        };
        {
            let mut menu = state.edit_menu.borrow_mut();
            menu.open = Some(shown.clone());
            menu.token = Some(token);
        }
        state.trace_menu(MenuEvent::Shown(commands));
        let at = NSPoint { x: f64::from(position.x), y: f64::from(position.y) };
        // SAFETY: `this` is a live view in a window; main thread. No
        // borrow is held: AppKit runs its loop inside.
        let chosen = unsafe { shown.pop_up(at, this) };
        {
            // Its items act while it shows; after that none names it.
            let mut menu = state.edit_menu.borrow_mut();
            menu.open = None;
            menu.token = None;
        }
        state.trace_menu(MenuEvent::Closed(chosen));
    })
}

/// A clipboard command, a paste with what the clipboard holds now.
pub fn clipboard_input(state: &ViewState, command: ClipboardCommand) -> InputKind {
    let (text, files) = match command {
        ClipboardCommand::Paste => {
            let content = state.paste_content();
            (content.text, content.files)
        }
        ClipboardCommand::Copy | ClipboardCommand::Cut => (None, Vec::new()),
    };
    InputKind::Clipboard(ClipboardInput { command, text, files })
}

fn command(this: Id_, input: impl FnOnce(&ViewState) -> InputKind) {
    autoreleasepool(|| {
        let Some(state) = state_of(this) else { return };
        let input = input(state);
        state.deliver(Pending::Input(input));
        after_messages(state);
    })
}

extern "C" fn cut(this: Id_, _cmd: Sel, _sender: Id_) {
    command(this, |s| clipboard_input(s, ClipboardCommand::Cut));
}

extern "C" fn copy(this: Id_, _cmd: Sel, _sender: Id_) {
    command(this, |s| clipboard_input(s, ClipboardCommand::Copy));
}

extern "C" fn paste(this: Id_, _cmd: Sel, _sender: Id_) {
    command(this, |s| clipboard_input(s, ClipboardCommand::Paste));
}

extern "C" fn select_all(this: Id_, _cmd: Sel, _sender: Id_) {
    command(this, |_| InputKind::SelectAll { token: None });
}

/// The edit menu's Select All: the token of the menu its item is in, only
/// while that exact menu shows. An item of a closed or replaced menu, or
/// one sent without its item, sends nothing.
extern "C" fn menu_select_all(this: Id_, _cmd: Sel, sender: Id_) {
    autoreleasepool(|| {
        let Some(state) = state_of(this) else { return };
        // SAFETY: `sender` is the chosen NSMenuItem or nil; `-menu` returns
        // its menu (+0) or nil, and nil answers nil.
        let menu: Id_ = unsafe { send(sender, sel!(c"menu"), ()) };
        let token = {
            let edit = state.edit_menu.borrow();
            let shows =
                edit.open.as_ref().is_some_and(|open| !menu.is_null() && open.as_ptr().cast() == menu);
            edit.token.filter(|_| shows)
        };
        let Some(token) = token else { return };
        state.deliver(Pending::Input(InputKind::SelectAll { token: Some(token) }));
        after_messages(state);
    })
}

/// The commands are enabled while a package runs. Which of them has
/// something to act on only the core knows: a command with nothing to do
/// comes back unconsumed (06 §9.5).
extern "C" fn validate_menu_item(this: Id_, _cmd: Sel, _item: Id_) -> BOOL {
    let running = state_of(this).is_some_and(|s| s.with_session(|s| s.launched()) == Some(true));
    if running { YES } else { NO }
}
