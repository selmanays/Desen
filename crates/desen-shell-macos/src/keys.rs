//! AppKit's key events as the core's `key` inputs (09 §4.4 item 5, 06
//! §6.2): key names, US-QWERTY physical names, the text a press types, the
//! chords the system keeps, modifier keys and which presses were sent.
//!
//! The platform copies the fields it needs out of each `NSEvent`; this is
//! plain data, so the table the web shell's `keys.js` keeps for
//! `KeyboardEvent.code` is here for AppKit's virtual key codes and tested
//! with recorded field values.

#![forbid(unsafe_code)]

use desen_core::unicode::{GeneralCategory, general_category, grapheme_count, simple_lowercase};
use desen_frame::{KeyInput, KeyPhase, Modifiers};

use crate::events::{FLAG_COMMAND, FLAG_CONTROL, FLAG_OPTION, FLAG_SHIFT, modifiers};

/// The fields of one key event.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KeyFields {
    /// `keyCode`: the virtual key code, the key's place on the keyboard.
    pub key_code: u16,
    /// `characters`: what the press types, dead keys applied.
    pub characters: String,
    /// `charactersByApplyingModifiers:0`: what the key types in the active
    /// layout without modifiers.
    pub unmodified: String,
    /// `charactersIgnoringModifiers`: what the key types with Shift alone;
    /// menus match their key equivalents against it.
    pub ignoring: String,
    pub modifier_flags: u64,
    /// `isARepeat`.
    pub repeat: bool,
}

/// How a key code is named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Code {
    /// A named key (06 §6.2).
    Named(&'static str),
    /// A key the shell never sends: Caps Lock, Fn, F13 and above, media
    /// keys, Num Lock (keypad Clear) and the JIS input-mode keys.
    Never,
    /// A character key, named by what it types.
    Character,
}

/// Virtual key codes (`kVK_…` in Carbon's `Events.h`).
mod vk {
    pub const RETURN: u16 = 0x24;
    pub const TAB: u16 = 0x30;
    pub const SPACE: u16 = 0x31;
    pub const DELETE: u16 = 0x33;
    /// The Enter key of old PowerBooks.
    pub const POWERBOOK_ENTER: u16 = 0x34;
    pub const ESCAPE: u16 = 0x35;
    pub const RIGHT_COMMAND: u16 = 0x36;
    pub const COMMAND: u16 = 0x37;
    pub const SHIFT: u16 = 0x38;
    pub const CAPS_LOCK: u16 = 0x39;
    pub const OPTION: u16 = 0x3A;
    pub const CONTROL: u16 = 0x3B;
    pub const RIGHT_SHIFT: u16 = 0x3C;
    pub const RIGHT_OPTION: u16 = 0x3D;
    pub const RIGHT_CONTROL: u16 = 0x3E;
    pub const FUNCTION: u16 = 0x3F;
    pub const KEYPAD_CLEAR: u16 = 0x47;
    pub const VOLUME_UP: u16 = 0x48;
    pub const VOLUME_DOWN: u16 = 0x49;
    pub const MUTE: u16 = 0x4A;
    pub const KEYPAD_ENTER: u16 = 0x4C;
    pub const JIS_EISU: u16 = 0x66;
    pub const JIS_KANA: u16 = 0x68;
    pub const CONTEXTUAL_MENU: u16 = 0x6E;
    /// Help on Apple keyboards; Insert on PC keyboards.
    pub const HELP: u16 = 0x72;
    pub const HOME: u16 = 0x73;
    pub const PAGE_UP: u16 = 0x74;
    pub const FORWARD_DELETE: u16 = 0x75;
    pub const END: u16 = 0x77;
    pub const PAGE_DOWN: u16 = 0x79;
    pub const LEFT_ARROW: u16 = 0x7B;
    pub const RIGHT_ARROW: u16 = 0x7C;
    pub const DOWN_ARROW: u16 = 0x7D;
    pub const UP_ARROW: u16 = 0x7E;
    /// F1 to F12, in order.
    pub const F1_TO_F12: [u16; 12] = [0x7A, 0x78, 0x63, 0x76, 0x60, 0x61, 0x62, 0x64, 0x65, 0x6D, 0x67, 0x6F];
    /// F13 to F20.
    pub const F13_TO_F20: [u16; 8] = [0x69, 0x6B, 0x71, 0x6A, 0x40, 0x4F, 0x50, 0x5A];
}

const F_NAMES: [&str; 12] = ["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12"];

fn code(key_code: u16) -> Code {
    use vk::*;
    if let Some(i) = F1_TO_F12.iter().position(|&c| c == key_code) {
        return Code::Named(F_NAMES[i]);
    }
    if F13_TO_F20.contains(&key_code) {
        return Code::Never;
    }
    match key_code {
        RETURN | KEYPAD_ENTER | POWERBOOK_ENTER => Code::Named("Enter"),
        TAB => Code::Named("Tab"),
        SPACE => Code::Named("Space"),
        DELETE => Code::Named("Backspace"),
        FORWARD_DELETE => Code::Named("Delete"),
        ESCAPE => Code::Named("Escape"),
        HELP => Code::Named("Insert"),
        HOME => Code::Named("Home"),
        END => Code::Named("End"),
        PAGE_UP => Code::Named("PageUp"),
        PAGE_DOWN => Code::Named("PageDown"),
        LEFT_ARROW => Code::Named("ArrowLeft"),
        RIGHT_ARROW => Code::Named("ArrowRight"),
        DOWN_ARROW => Code::Named("ArrowDown"),
        UP_ARROW => Code::Named("ArrowUp"),
        SHIFT | RIGHT_SHIFT => Code::Named("Shift"),
        CONTROL | RIGHT_CONTROL => Code::Named("Ctrl"),
        OPTION | RIGHT_OPTION => Code::Named("Alt"),
        COMMAND | RIGHT_COMMAND => Code::Named("Cmd"),
        CONTEXTUAL_MENU => Code::Named("Menu"),
        CAPS_LOCK | FUNCTION | KEYPAD_CLEAR | VOLUME_UP | VOLUME_DOWN | MUTE | JIS_EISU | JIS_KANA => {
            Code::Never
        }
        _ => Code::Character,
    }
}

/// The US-QWERTY name of the key at `key_code` (09 §4.4 item 5), or
/// `None` for a key US-QWERTY lacks: the ISO key left of Z and the JIS
/// Yen and underscore keys. The same table as the web shell's `keys.js`.
pub fn physical_name(key_code: u16) -> Option<&'static str> {
    if let Code::Named(name) = code(key_code) {
        return Some(name);
    }
    Some(match key_code {
        0x00 => "a",
        0x01 => "s",
        0x02 => "d",
        0x03 => "f",
        0x04 => "h",
        0x05 => "g",
        0x06 => "z",
        0x07 => "x",
        0x08 => "c",
        0x09 => "v",
        0x0B => "b",
        0x0C => "q",
        0x0D => "w",
        0x0E => "e",
        0x0F => "r",
        0x10 => "y",
        0x11 => "t",
        0x12 => "1",
        0x13 => "2",
        0x14 => "3",
        0x15 => "4",
        0x16 => "6",
        0x17 => "5",
        0x18 => "=",
        0x19 => "9",
        0x1A => "7",
        0x1B => "-",
        0x1C => "8",
        0x1D => "0",
        0x1E => "]",
        0x1F => "o",
        0x20 => "u",
        0x21 => "[",
        0x22 => "i",
        0x23 => "p",
        0x25 => "l",
        0x26 => "j",
        0x27 => "'",
        0x28 => "k",
        0x29 => ";",
        0x2A => "\\",
        0x2B => ",",
        0x2C => "/",
        0x2D => "n",
        0x2E => "m",
        0x2F => ".",
        0x32 => "`",
        // The keypad.
        0x41 => ".",
        0x43 => "*",
        0x45 => "plus",
        0x4B => "/",
        0x4E => "-",
        0x51 => "=",
        0x52 => "0",
        0x53 => "1",
        0x54 => "2",
        0x55 => "3",
        0x56 => "4",
        0x57 => "5",
        0x58 => "6",
        0x59 => "7",
        0x5B => "8",
        0x5C => "9",
        0x5F => ",",
        _ => return None,
    })
}

/// AppKit's function-key characters (`NSUpArrowFunctionKey` and the rest):
/// Unicode's private use area from U+F700.
fn is_function_key_char(c: char) -> bool {
    ('\u{F700}'..='\u{F8FF}').contains(&c)
}

/// A character a key press types: not a control character and not one of
/// AppKit's function-key characters.
fn is_typed(c: char) -> bool {
    general_category(c) != GeneralCategory::Cc && !is_function_key_char(c)
}

/// Text a key press types: at least one character, none a control or
/// function-key character.
pub fn types_text(text: &str) -> bool {
    !text.is_empty() && text.chars().all(is_typed)
}

/// The key name of a character: exactly one grapheme, not whitespace,
/// lowercased by the simple mapping, `+` written `plus` (06 §6.2 item 1).
fn char_name(text: &str) -> Option<String> {
    if grapheme_count(text) != 1 || !text.chars().all(is_typed) || text.chars().any(char::is_whitespace) {
        return None;
    }
    if text == "+" {
        return Some("plus".into());
    }
    Some(text.chars().map(simple_lowercase).collect())
}

/// The key name of a press (06 §6.2), or `None` for a key the shell never
/// sends. A character key is named by what it types in the active layout
/// without modifiers; when that names nothing (a key that is dead on its
/// own), by what it types with Shift alone, then by its US-QWERTY name.
pub fn key_name(f: &KeyFields) -> Option<String> {
    match code(f.key_code) {
        Code::Named(name) => Some(name.into()),
        Code::Never => None,
        Code::Character => char_name(&f.unmodified)
            .or_else(|| char_name(&f.ignoring))
            .or_else(|| physical_name(f.key_code).filter(|p| p.chars().count() == 1).map(String::from)),
    }
}

/// The text a press types (09 §6.3), or `None`: Control and Command
/// chords type nothing; Option types the layout's characters, as it does
/// in every Mac text field; named keys type nothing but Space, which types
/// its character (a no-break space with Option).
pub fn key_text(f: &KeyFields) -> Option<String> {
    let m = modifiers(f.modifier_flags);
    if m.ctrl || m.cmd {
        return None;
    }
    let typed = types_text(&f.characters).then(|| f.characters.clone());
    match code(f.key_code) {
        Code::Named("Space") => typed.or_else(|| Some(" ".into())),
        Code::Named(_) | Code::Never => None,
        Code::Character => typed,
    }
}

/// A dead key: a character key pressed without Control or Command that
/// typed nothing. It starts a composition (09 §6.3 item 2), so it is
/// never sent.
pub fn is_dead(f: &KeyFields) -> bool {
    let m = modifiers(f.modifier_flags);
    code(f.key_code) == Code::Character && !m.ctrl && !m.cmd && f.characters.is_empty()
}

/// The `key` input of a press or release, without clipboard content, or
/// `None` for a key the shell never sends. `physical` falls back to the
/// key name for a key US-QWERTY lacks, as the web shell's does.
pub fn key_input(f: &KeyFields, kind: KeyPhase) -> Option<KeyInput> {
    let key = key_name(f)?;
    let physical = physical_name(f.key_code).map_or_else(|| key.clone(), String::from);
    let text = if kind == KeyPhase::Down { key_text(f) } else { None };
    Some(KeyInput {
        kind,
        key,
        physical,
        text,
        repeat: kind == KeyPhase::Down && f.repeat,
        modifiers: modifiers(f.modifier_flags),
        clipboard: None,
    })
}

/// A chord the system keeps (09 §4.4 item 5): the app and window chords of
/// every Mac app's menus, which reach the menu bar and never the core.
/// Quit ⌘Q, Close ⌘W, Hide ⌘H, Hide Others ⌥⌘H, Minimize ⌘M, Full Screen
/// ⌃⌘F, and the next and previous window ⌘` and ⇧⌘`. The switcher (⌘Tab),
/// Spotlight and screenshots never reach an app. Menus match what the key
/// types with Shift alone; the key's own character counts too.
pub fn is_reserved(f: &KeyFields) -> bool {
    let m = modifiers(f.modifier_flags);
    if !m.cmd {
        return false;
    }
    let matches = |key: &str| {
        [&f.ignoring, &f.unmodified].iter().any(|typed| typed.chars().map(simple_lowercase).eq(key.chars()))
    };
    let only = |shift: bool, ctrl: bool, alt: bool| m.shift == shift && m.ctrl == ctrl && m.alt == alt;
    (only(false, false, false) && ["q", "w", "h", "m", "`"].iter().any(|k| matches(k)))
        || (only(false, false, true) && matches("h"))
        || (only(false, true, false) && matches("f"))
        || (only(true, false, false) && (matches("`") || matches("~")))
}

/// Whether the view takes a chord AppKit offers it as a key equivalent,
/// before the menus see it: a Command chord the system does not keep
/// ([`is_reserved`]), while the view is the first responder of the key
/// window. AppKit offers key equivalents to every view of its windows.
pub fn takes_key_equivalent(f: &KeyFields, key_window: bool, first_responder: bool) -> bool {
    modifiers(f.modifier_flags).cmd && key_window && first_responder && !is_reserved(f)
}

/// The modifier key a `flagsChanged:` event is about and whether it went
/// down, or `None` for Caps Lock, Fn and anything else. The left and right
/// keys have their own device bits in `modifierFlags`; an event without
/// device bits falls back to the side-less flag.
pub fn modifier_change(key_code: u16, flags: u64) -> Option<(&'static str, bool)> {
    // `NX_DEVICE…KEYMASK`.
    let (name, device, generic) = match key_code {
        vk::SHIFT => ("Shift", 0x0002, FLAG_SHIFT),
        vk::RIGHT_SHIFT => ("Shift", 0x0004, FLAG_SHIFT),
        vk::CONTROL => ("Ctrl", 0x0001, FLAG_CONTROL),
        vk::RIGHT_CONTROL => ("Ctrl", 0x2000, FLAG_CONTROL),
        vk::OPTION => ("Alt", 0x0020, FLAG_OPTION),
        vk::RIGHT_OPTION => ("Alt", 0x0040, FLAG_OPTION),
        vk::COMMAND => ("Cmd", 0x0008, FLAG_COMMAND),
        vk::RIGHT_COMMAND => ("Cmd", 0x0010, FLAG_COMMAND),
        _ => return None,
    };
    const DEVICE_BITS: u64 = 0x0002 | 0x0004 | 0x0001 | 0x2000 | 0x0020 | 0x0040 | 0x0008 | 0x0010;
    let down = if flags & DEVICE_BITS != 0 { flags & device != 0 } else { flags & generic != 0 };
    Some((name, down))
}

/// The input of a modifier key going down or up.
pub fn modifier_input(key_code: u16, flags: u64) -> Option<KeyInput> {
    let (name, down) = modifier_change(key_code, flags)?;
    Some(KeyInput {
        kind: if down { KeyPhase::Down } else { KeyPhase::Up },
        key: name.into(),
        physical: name.into(),
        text: None,
        repeat: false,
        modifiers: modifiers(flags),
        clipboard: None,
    })
}

/// The presses that went to the core, by key code, so each release goes
/// with its press's names and a release whose press was never sent (one
/// an IME took, or one held when the window became key) is never sent
/// (06 §6.1 item 1). Losing key-window status forgets them all: the core
/// ends every held key then (06 §5.11 item 2).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KeysDown {
    down: Vec<(u16, String, String)>,
}

impl KeysDown {
    pub fn new() -> Self {
        KeysDown { down: Vec::new() }
    }

    /// A press of `key_code` went to the core.
    pub fn pressed(&mut self, key_code: u16, input: &KeyInput) {
        if !self.down.iter().any(|(code, _, _)| *code == key_code) {
            self.down.push((key_code, input.key.clone(), input.physical.clone()));
        }
    }

    /// The release of `key_code` with `modifiers`, if its press was sent.
    pub fn released(&mut self, key_code: u16, modifiers: Modifiers) -> Option<KeyInput> {
        let at = self.down.iter().position(|(code, _, _)| *code == key_code)?;
        let (_, key, physical) = self.down.remove(at);
        Some(KeyInput {
            kind: KeyPhase::Up,
            key,
            physical,
            text: None,
            repeat: false,
            modifiers,
            clipboard: None,
        })
    }

    pub fn is_down(&self, key_code: u16) -> bool {
        self.down.iter().any(|(code, _, _)| *code == key_code)
    }

    pub fn clear(&mut self) {
        self.down.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key_code: u16, characters: &str, unmodified: &str, flags: u64) -> KeyFields {
        KeyFields {
            key_code,
            characters: characters.into(),
            unmodified: unmodified.into(),
            ignoring: unmodified.into(),
            modifier_flags: flags,
            repeat: false,
        }
    }

    fn named(key_code: u16) -> Option<String> {
        key_name(&press(key_code, "", "", 0))
    }

    #[test]
    fn named_keys_by_their_code() {
        let cases = [
            (0x24, "Enter"),
            (0x4C, "Enter"),
            (0x30, "Tab"),
            (0x31, "Space"),
            (0x33, "Backspace"),
            (0x75, "Delete"),
            (0x35, "Escape"),
            (0x72, "Insert"),
            (0x73, "Home"),
            (0x77, "End"),
            (0x74, "PageUp"),
            (0x79, "PageDown"),
            (0x7B, "ArrowLeft"),
            (0x7C, "ArrowRight"),
            (0x7D, "ArrowDown"),
            (0x7E, "ArrowUp"),
            (0x7A, "F1"),
            (0x6F, "F12"),
            (0x38, "Shift"),
            (0x3C, "Shift"),
            (0x3B, "Ctrl"),
            (0x3A, "Alt"),
            (0x37, "Cmd"),
            (0x36, "Cmd"),
            (0x6E, "Menu"),
        ];
        for (code, name) in cases {
            assert_eq!(named(code).as_deref(), Some(name), "{code:#x}");
            assert_eq!(physical_name(code), Some(name), "{code:#x}");
        }
        // F13 and above, Caps Lock, Fn, media keys, Num Lock, JIS modes.
        for code in [0x69, 0x5A, 0x39, 0x3F, 0x48, 0x4A, 0x47, 0x66, 0x68] {
            assert_eq!(key_name(&press(code, "x", "x", 0)), None, "{code:#x}");
        }
    }

    #[test]
    fn characters_by_what_the_layout_types_without_modifiers() {
        let name = |f: KeyFields| key_name(&f);
        assert_eq!(name(press(0x00, "a", "a", 0)).as_deref(), Some("a"));
        // Shift: the name is the unshifted character.
        assert_eq!(name(press(0x00, "A", "a", FLAG_SHIFT)).as_deref(), Some("a"));
        assert_eq!(name(press(0x12, "!", "1", FLAG_SHIFT)).as_deref(), Some("1"));
        // Option types another character; the key keeps its name.
        assert_eq!(name(press(0x00, "å", "a", FLAG_OPTION)).as_deref(), Some("a"));
        // Turkish Q: the key right of L types ş; İ lowercases to i.
        assert_eq!(name(press(0x29, "Ş", "ş", FLAG_SHIFT)).as_deref(), Some("ş"));
        assert_eq!(name(press(0x27, "İ", "İ", 0)).as_deref(), Some("i"));
        // Russian: the key at A types ф.
        assert_eq!(name(press(0x00, "ф", "ф", 0)).as_deref(), Some("ф"));
        // AZERTY: the key at Q is named a.
        assert_eq!(name(press(0x0C, "a", "a", 0)).as_deref(), Some("a"));
        // The keypad: its character; + is plus.
        assert_eq!(name(press(0x45, "+", "+", 0)).as_deref(), Some("plus"));
        assert_eq!(name(press(0x59, "7", "7", 0)).as_deref(), Some("7"));
        // A key dead on its own (French ^): what it types with Shift, else
        // its US-QWERTY name.
        let mut dead = press(0x21, "", "", 0);
        dead.ignoring = "¨".into();
        assert_eq!(name(dead.clone()).as_deref(), Some("¨"));
        dead.ignoring.clear();
        assert_eq!(name(dead).as_deref(), Some("["));
        // Nothing usable and no US-QWERTY name: never sent.
        assert_eq!(name(press(0x0A, "", "", 0)), None);
        assert_eq!(name(press(0x0A, "§", "§", 0)).as_deref(), Some("§"));
        // Control characters and function-key characters name nothing.
        assert_eq!(name(press(0x00, "\u{1}", "\u{1}", FLAG_CONTROL)).as_deref(), Some("a"));
        assert_eq!(char_name("\u{F704}"), None);
        assert_eq!(char_name("ab"), None);
        assert_eq!(char_name("👍🏽").as_deref(), Some("👍🏽"));
        assert_eq!(char_name(" "), None);
        assert_eq!(char_name("\u{A0}"), None);
    }

    #[test]
    fn physical_names_are_us_qwerty() {
        assert_eq!(physical_name(0x06), Some("z"));
        assert_eq!(physical_name(0x0C), Some("q"));
        assert_eq!(physical_name(0x59), Some("7"));
        assert_eq!(physical_name(0x27), Some("'"));
        assert_eq!(physical_name(0x45), Some("plus"));
        assert_eq!(physical_name(0x0A), None, "the ISO key has no US-QWERTY name");
        // A key without one uses its key name.
        let input = key_input(&press(0x0A, "§", "§", 0), KeyPhase::Down).unwrap();
        assert_eq!((input.key.as_str(), input.physical.as_str()), ("§", "§"));
        // Cyrillic: the name is the layout's, the physical is QWERTY's.
        let input = key_input(&press(0x06, "я", "я", FLAG_COMMAND), KeyPhase::Down).unwrap();
        assert_eq!((input.key.as_str(), input.physical.as_str()), ("я", "z"));
    }

    #[test]
    fn the_text_a_press_types() {
        let text = key_text;
        assert_eq!(text(&press(0x00, "A", "a", FLAG_SHIFT)).as_deref(), Some("A"));
        assert_eq!(text(&press(0x00, "å", "a", FLAG_OPTION)).as_deref(), Some("å"), "Option types");
        assert_eq!(text(&press(0x00, "a", "a", FLAG_COMMAND)), None);
        assert_eq!(text(&press(0x00, "\u{1}", "a", FLAG_CONTROL)), None);
        assert_eq!(text(&press(0x31, " ", " ", 0)).as_deref(), Some(" "));
        assert_eq!(text(&press(0x31, "\u{A0}", " ", FLAG_OPTION)).as_deref(), Some("\u{A0}"));
        assert_eq!(text(&press(0x31, " ", " ", FLAG_CONTROL)), None);
        assert_eq!(text(&press(0x24, "\r", "\r", 0)), None);
        assert_eq!(text(&press(0x30, "\t", "\t", 0)), None);
        assert_eq!(text(&press(0x7B, "\u{F702}", "\u{F702}", 0)), None);
        // A dead key then a letter: the composed character.
        assert_eq!(text(&press(0x0E, "é", "e", 0)).as_deref(), Some("é"));
        // A dead key then a letter it does not combine with: both.
        assert_eq!(text(&press(0x07, "´x", "x", 0)).as_deref(), Some("´x"));
        assert!(is_dead(&press(0x0E, "", "e", FLAG_OPTION)));
        assert!(!is_dead(&press(0x0E, "", "e", FLAG_COMMAND)));
        assert!(!is_dead(&press(0x7B, "", "", 0)), "a named key is never dead");
    }

    #[test]
    fn inputs_carry_repeat_and_modifiers() {
        let mut f = press(0x00, "a", "a", FLAG_SHIFT | FLAG_OPTION);
        f.repeat = true;
        let down = key_input(&f, KeyPhase::Down).unwrap();
        assert!(down.repeat);
        assert_eq!(down.modifiers, Modifiers { shift: true, alt: true, ..Modifiers::default() });
        assert_eq!(down.clipboard, None);
        let up = key_input(&f, KeyPhase::Up).unwrap();
        assert_eq!((up.text, up.repeat), (None, false), "a release types nothing and never repeats");
    }

    #[test]
    fn the_system_keeps_its_chords() {
        let chord = |ignoring: &str, flags: u64| {
            let mut f = press(0x0C, ignoring, ignoring, flags);
            f.ignoring = ignoring.into();
            is_reserved(&f)
        };
        for key in ["q", "w", "h", "m", "`", "Q"] {
            assert!(chord(key, FLAG_COMMAND), "⌘{key}");
        }
        assert!(chord("h", FLAG_COMMAND | FLAG_OPTION), "Hide Others");
        assert!(chord("f", FLAG_COMMAND | FLAG_CONTROL), "Full Screen");
        assert!(chord("~", FLAG_COMMAND | FLAG_SHIFT), "the previous window");
        // Everything else goes to the core.
        assert!(!chord("c", FLAG_COMMAND));
        assert!(!chord("v", FLAG_COMMAND));
        assert!(!chord("q", FLAG_COMMAND | FLAG_SHIFT));
        assert!(!chord("w", FLAG_COMMAND | FLAG_OPTION));
        assert!(!chord("f", FLAG_COMMAND));
        assert!(!chord("q", FLAG_CONTROL));
        assert!(!chord("q", 0));
        // A layout whose ⌘ key types another character: the unmodified one
        // counts too.
        let mut dvorak = press(0x07, "q", "q", FLAG_COMMAND);
        dvorak.ignoring = "x".into();
        assert!(is_reserved(&dvorak));
    }

    #[test]
    fn the_view_takes_the_command_chords_of_its_key_window() {
        let copy = press(0x08, "c", "c", FLAG_COMMAND);
        assert!(takes_key_equivalent(&copy, true, true));
        assert!(!takes_key_equivalent(&copy, false, true), "a window that is not key");
        assert!(!takes_key_equivalent(&copy, true, false), "another responder has the keys");
        let quit = press(0x0C, "q", "q", FLAG_COMMAND);
        assert!(!takes_key_equivalent(&quit, true, true), "the menus have ⌘Q");
        let control = press(0x08, "\u{3}", "c", FLAG_CONTROL);
        assert!(!takes_key_equivalent(&control, true, true), "not a Command chord");
    }

    #[test]
    fn modifier_keys_go_down_and_up() {
        // Device bits tell the sides apart.
        assert_eq!(modifier_change(0x38, FLAG_SHIFT | 0x102), Some(("Shift", true)));
        assert_eq!(modifier_change(0x3C, FLAG_SHIFT | 0x102), Some(("Shift", false)), "the left one is down");
        assert_eq!(modifier_change(0x38, 0x100), Some(("Shift", false)));
        assert_eq!(modifier_change(0x36, FLAG_COMMAND | 0x110), Some(("Cmd", true)));
        assert_eq!(modifier_change(0x3E, FLAG_CONTROL | 0x2100), Some(("Ctrl", true)));
        assert_eq!(modifier_change(0x3D, FLAG_OPTION | 0x140), Some(("Alt", true)));
        // Without device bits the side-less flag decides.
        assert_eq!(modifier_change(0x3A, FLAG_OPTION), Some(("Alt", true)));
        assert_eq!(modifier_change(0x3A, 0), Some(("Alt", false)));
        // Caps Lock and Fn are never sent.
        assert_eq!(modifier_change(0x39, 1 << 16), None);
        assert_eq!(modifier_change(0x3F, 1 << 23), None);
        let down = modifier_input(0x37, FLAG_COMMAND | 0x108).unwrap();
        assert_eq!((down.kind, down.key.as_str(), down.physical.as_str()), (KeyPhase::Down, "Cmd", "Cmd"));
        assert!(down.modifiers.cmd && down.text.is_none());
    }

    #[test]
    fn a_release_follows_only_a_sent_press() {
        let mut keys = KeysDown::new();
        let none = Modifiers::default();
        assert_eq!(keys.released(0x00, none), None, "never pressed");
        let a = key_input(&press(0x00, "a", "a", 0), KeyPhase::Down).unwrap();
        keys.pressed(0x00, &a);
        keys.pressed(0x00, &a);
        assert!(keys.is_down(0x00));
        // The release keeps the press's names, whatever the layout says now.
        let up = keys.released(0x00, Modifiers { shift: true, ..none }).unwrap();
        assert_eq!((up.kind, up.key.as_str(), up.physical.as_str()), (KeyPhase::Up, "a", "a"));
        assert!(up.modifiers.shift);
        assert_eq!(keys.released(0x00, none), None, "once");
        keys.pressed(0x01, &a);
        keys.clear();
        assert_eq!(keys.released(0x01, none), None, "forgotten when the window lost key status");
    }
}
