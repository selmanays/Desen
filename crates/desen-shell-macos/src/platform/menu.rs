//! The menus: the menu bar with the app, File, Edit and Window menus, and
//! the edit menu of a text input or selectable text (09 §5.10 item 4).
//!
//! Every item goes along the responder chain: the app's items to the
//! application, Close and the Window items to the key window, the Edit
//! items to the view. The Edit items show their chords, but the view takes
//! Command chords first, as keys (09 §4.4 item 6); the items answer
//! clicks. The key equivalents of the other items are the chords the
//! system keeps ([`crate::keys::is_reserved`]).

use desen_frame::EditCommand;

use super::appkit::{NSApplication, NSMenu, NSMenuItem};
use super::ffi::Object;
use super::objc::{Error, Id, MainThread, Sel, sel};
use crate::events::{FLAG_COMMAND, FLAG_CONTROL, FLAG_OPTION};

/// The menu bar. `app_name` names the app in its About, Hide and Quit
/// items.
pub fn main_menu(mt: MainThread, app: &NSApplication, app_name: &str) -> Result<Id<NSMenu>, Error> {
    let bar = NSMenu::new(mt)?;
    bar.add(&*app_menu(mt, app, app_name)?);
    bar.add(&*submenu(mt, "File", &[Item::new("Close", sel!(c"performClose:"), "w")])?);
    bar.add(&*edit_menu(mt)?);
    let (window_item, window_menu) = submenu_with_menu(
        mt,
        "Window",
        &[
            Item::new("Minimize", sel!(c"performMiniaturize:"), "m"),
            Item::new("Zoom", sel!(c"performZoom:"), ""),
            Item::with_modifiers(
                "Enter Full Screen",
                sel!(c"toggleFullScreen:"),
                "f",
                FLAG_CONTROL | FLAG_COMMAND,
            ),
            Item::Separator,
            Item::new("Bring All to Front", sel!(c"arrangeInFront:"), ""),
        ],
    )?;
    bar.add(&window_item);
    // AppKit lists the app's windows in its Windows menu.
    app.set_windows_menu(&window_menu);
    Ok(bar)
}

/// One item of a menu.
enum Item {
    Action { title: String, action: Sel, key: &'static str, modifiers: u64 },
    Separator,
}

impl Item {
    fn new(title: &str, action: Sel, key: &'static str) -> Item {
        Item::with_modifiers(title, action, key, FLAG_COMMAND)
    }

    fn with_modifiers(title: &str, action: Sel, key: &'static str, modifiers: u64) -> Item {
        Item::Action { title: title.into(), action, key, modifiers }
    }

    fn make(&self, mt: MainThread) -> Result<Id<NSMenuItem>, Error> {
        match self {
            Item::Action { title, action, key, modifiers } => {
                let item = NSMenuItem::new(mt, title, Some(*action), key)?;
                if *modifiers != FLAG_COMMAND {
                    item.set_modifiers(*modifiers);
                }
                Ok(item)
            }
            Item::Separator => NSMenuItem::separator(mt),
        }
    }
}

fn submenu_with_menu(
    mt: MainThread,
    title: &str,
    items: &[Item],
) -> Result<(Id<NSMenuItem>, Id<NSMenu>), Error> {
    let item = NSMenuItem::new(mt, title, None, "")?;
    let menu = NSMenu::new(mt)?;
    menu.set_title(title)?;
    for entry in items {
        menu.add(&*entry.make(mt)?);
    }
    item.set_submenu(&menu);
    Ok((item, menu))
}

fn submenu(mt: MainThread, title: &str, items: &[Item]) -> Result<Id<NSMenuItem>, Error> {
    submenu_with_menu(mt, title, items).map(|(item, _)| item)
}

/// About, Services, Hide, Hide Others, Show All and Quit.
fn app_menu(mt: MainThread, app: &NSApplication, name: &str) -> Result<Id<NSMenuItem>, Error> {
    let (item, menu) = submenu_with_menu(
        mt,
        name,
        &[Item::new(&format!("About {name}"), sel!(c"orderFrontStandardAboutPanel:"), ""), Item::Separator],
    )?;
    let (services_item, services) = submenu_with_menu(mt, "Services", &[])?;
    menu.add(&services_item);
    // AppKit fills the Services menu.
    app.set_services_menu(&services);
    for entry in [
        Item::Separator,
        Item::new(&format!("Hide {name}"), sel!(c"hide:"), "h"),
        Item::with_modifiers("Hide Others", sel!(c"hideOtherApplications:"), "h", FLAG_OPTION | FLAG_COMMAND),
        Item::new("Show All", sel!(c"unhideAllApplications:"), ""),
        Item::Separator,
        Item::new(&format!("Quit {name}"), sel!(c"terminate:"), "q"),
    ] {
        menu.add(&*entry.make(mt)?);
    }
    Ok(item)
}

/// The Edit menu. AppKit adds its own items to a menu titled Edit (Emoji
/// & Symbols, Dictation), which reach the view through the input method.
fn edit_menu(mt: MainThread) -> Result<Id<NSMenuItem>, Error> {
    let items: Vec<Item> = [EditCommand::Cut, EditCommand::Copy, EditCommand::Paste, EditCommand::SelectAll]
        .into_iter()
        .map(|command| {
            let (title, action, key) = edit_item(command);
            Item::new(title, action, key)
        })
        .collect();
    submenu(mt, "Edit", &items)
}

/// The title, action and key equivalent of an edit command's item.
pub fn edit_item(command: EditCommand) -> (&'static str, Sel, &'static str) {
    match command {
        EditCommand::Cut => ("Cut", sel!(c"cut:"), "x"),
        EditCommand::Copy => ("Copy", sel!(c"copy:"), "c"),
        EditCommand::Paste => ("Paste", sel!(c"paste:"), "v"),
        EditCommand::SelectAll => ("Select All", sel!(c"selectAll:"), "a"),
    }
}

/// The edit menu of an `edit-menu` request (09 §5.10 item 4): the
/// `commands` the target can run now, in order, sending their actions to
/// `target`. The core decided which run, so the items are enabled as
/// they are.
pub fn edit_menu_for(
    mt: MainThread,
    commands: &[EditCommand],
    target: *mut Object,
) -> Result<Id<NSMenu>, Error> {
    let menu = NSMenu::new(mt)?;
    menu.set_autoenables_items(false);
    for &command in commands {
        let (title, action, _) = edit_item(command);
        // Its Select All names its menu (09 §4.4 item 7); the Edit menu's does not.
        let action = if command == EditCommand::SelectAll { sel!(c"desenMenuSelectAll:") } else { action };
        let item = NSMenuItem::new(mt, title, Some(action), "")?;
        item.set_target(target);
        menu.add(&item);
    }
    Ok(menu)
}
