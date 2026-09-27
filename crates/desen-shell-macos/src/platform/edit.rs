//! The Edit menu's commands (09 §4.4 items 6–7, schema/03 M4, C13): Cut,
//! Copy and Paste are `clipboard` inputs, a paste with the clipboard's
//! text and files read at that moment, and Select All is `select-all`.
//! Their items send the standard actions along the responder chain, to
//! the view as the window's first responder.

use desen_frame::{ClipboardCommand, ClipboardInput, InputKind};

use super::ffi::{BOOL, NO, Object, YES};
use super::objc::{Method, Sel, autoreleasepool, method};
use super::view::{Pending, ViewState, after_messages, state_of};

type Id_ = *mut Object;

/// The actions `DesenView` answers.
pub fn methods() -> Vec<Method> {
    type Action = extern "C" fn(Id_, Sel, Id_);
    vec![
        method(c"cut:", cut as Action),
        method(c"copy:", copy as Action),
        method(c"paste:", paste as Action),
        method(c"selectAll:", select_all as Action),
        method(c"validateMenuItem:", validate_menu_item as extern "C" fn(Id_, Sel, Id_) -> BOOL),
    ]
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
    command(this, |_| InputKind::SelectAll);
}

/// The commands are enabled while a package runs. Which of them has
/// something to act on only the core knows: a command with nothing to do
/// comes back unconsumed (06 §9.5).
extern "C" fn validate_menu_item(this: Id_, _cmd: Sel, _item: Id_) -> BOOL {
    let running = state_of(this).is_some_and(|s| s.with_session(|s| s.launched()) == Some(true));
    if running { YES } else { NO }
}
