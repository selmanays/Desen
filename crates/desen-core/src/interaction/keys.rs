//! Key names, chords and keyboard matching (spec 06 §5.11, §6.1–§6.7).
//!
//! The parse functions return precise errors so the checker can report
//! D2108 with the offending part and a suggestion.

use desen_frame::{ClipboardCommand, Direction, KeyInput, KeyPhase, Modifiers, Os, ShellKind};

use super::{CharData, Segmenter, is_apple, is_single_grapheme};

/// A named key of the 06 §6.2 grammar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NamedKey {
    Enter,
    Escape,
    Tab,
    Space,
    Backspace,
    Delete,
    Insert,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    ArrowStart,
    ArrowEnd,
    Home,
    End,
    PageUp,
    PageDown,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    Shift,
    Ctrl,
    Alt,
    Cmd,
    Menu,
}

const NAMED_KEYS: [(NamedKey, &str); 34] = [
    (NamedKey::Enter, "Enter"),
    (NamedKey::Escape, "Escape"),
    (NamedKey::Tab, "Tab"),
    (NamedKey::Space, "Space"),
    (NamedKey::Backspace, "Backspace"),
    (NamedKey::Delete, "Delete"),
    (NamedKey::Insert, "Insert"),
    (NamedKey::ArrowUp, "ArrowUp"),
    (NamedKey::ArrowDown, "ArrowDown"),
    (NamedKey::ArrowLeft, "ArrowLeft"),
    (NamedKey::ArrowRight, "ArrowRight"),
    (NamedKey::ArrowStart, "ArrowStart"),
    (NamedKey::ArrowEnd, "ArrowEnd"),
    (NamedKey::Home, "Home"),
    (NamedKey::End, "End"),
    (NamedKey::PageUp, "PageUp"),
    (NamedKey::PageDown, "PageDown"),
    (NamedKey::F1, "F1"),
    (NamedKey::F2, "F2"),
    (NamedKey::F3, "F3"),
    (NamedKey::F4, "F4"),
    (NamedKey::F5, "F5"),
    (NamedKey::F6, "F6"),
    (NamedKey::F7, "F7"),
    (NamedKey::F8, "F8"),
    (NamedKey::F9, "F9"),
    (NamedKey::F10, "F10"),
    (NamedKey::F11, "F11"),
    (NamedKey::F12, "F12"),
    (NamedKey::Shift, "Shift"),
    (NamedKey::Ctrl, "Ctrl"),
    (NamedKey::Alt, "Alt"),
    (NamedKey::Cmd, "Cmd"),
    (NamedKey::Menu, "Menu"),
];

impl NamedKey {
    /// The key's name as written in filters, chords and `event.key`.
    pub fn name(self) -> &'static str {
        NAMED_KEYS.iter().find(|(key, _)| *key == self).map_or("", |(_, name)| name)
    }

    /// The named key called `name`, case-sensitively.
    pub fn from_name(name: &str) -> Option<NamedKey> {
        NAMED_KEYS.iter().find(|(_, n)| *n == name).map(|(key, _)| *key)
    }

    /// `Shift`, `Ctrl`, `Alt` or `Cmd`.
    pub fn is_modifier(self) -> bool {
        matches!(self, NamedKey::Shift | NamedKey::Ctrl | NamedKey::Alt | NamedKey::Cmd)
    }
}

/// A key name (06 §6.2 `keyname`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum KeyName {
    Named(NamedKey),
    /// The `+` key, named `plus`.
    Plus,
    /// A character key: one grapheme, its own simple lowercase mapping.
    Char(String),
}

impl KeyName {
    /// The name as written.
    pub fn as_str(&self) -> &str {
        match self {
            KeyName::Named(key) => key.name(),
            KeyName::Plus => "plus",
            KeyName::Char(text) => text,
        }
    }

    /// The physical key name a filter or chord key stands for in a thing of
    /// `direction`: `ArrowStart` and `ArrowEnd` resolve (06 §6.2 item 5).
    pub fn resolve(&self, direction: Direction) -> &str {
        match (self, direction) {
            (KeyName::Named(NamedKey::ArrowStart), Direction::Ltr)
            | (KeyName::Named(NamedKey::ArrowEnd), Direction::Rtl) => "ArrowLeft",
            (KeyName::Named(NamedKey::ArrowStart), Direction::Rtl)
            | (KeyName::Named(NamedKey::ArrowEnd), Direction::Ltr) => "ArrowRight",
            _ => self.as_str(),
        }
    }
}

/// Why a key name is malformed (D2108).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyNameError {
    Empty,
    /// Neither a named key nor exactly one grapheme.
    NotOneGrapheme,
    /// The `+` character; the key is written `plus`.
    PlusSign,
    /// A whitespace character; the space bar is `Space`.
    Whitespace,
    /// A character that is not its own simple lowercase mapping.
    NotLowercase {
        lowercase: String,
    },
}

/// Parses a key name (a `key(name)` filter or the key of a chord).
pub fn parse_key_name(
    text: &str,
    seg: &impl Segmenter,
    chars: &impl CharData,
) -> Result<KeyName, KeyNameError> {
    if text.is_empty() {
        return Err(KeyNameError::Empty);
    }
    if let Some(key) = NamedKey::from_name(text) {
        return Ok(KeyName::Named(key));
    }
    if text == "plus" {
        return Ok(KeyName::Plus);
    }
    if !is_single_grapheme(seg, text) {
        return Err(KeyNameError::NotOneGrapheme);
    }
    if text == "+" {
        return Err(KeyNameError::PlusSign);
    }
    if text.chars().any(char::is_whitespace) {
        return Err(KeyNameError::Whitespace);
    }
    let lowercase: String = text.chars().map(|c| chars.simple_lowercase(c)).collect();
    if lowercase != text {
        return Err(KeyNameError::NotLowercase { lowercase });
    }
    Ok(KeyName::Char(text.to_string()))
}

/// A chord modifier as written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChordModifier {
    Mod,
    Cmd,
    Ctrl,
    Alt,
    Shift,
}

impl ChordModifier {
    fn from_name(name: &str) -> Option<ChordModifier> {
        match name {
            "mod" => Some(ChordModifier::Mod),
            "cmd" => Some(ChordModifier::Cmd),
            "ctrl" => Some(ChordModifier::Ctrl),
            "alt" => Some(ChordModifier::Alt),
            "shift" => Some(ChordModifier::Shift),
            _ => None,
        }
    }
}

/// The modifier set of a chord; `mod_key` is the written `mod`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ChordModifiers {
    pub mod_key: bool,
    pub cmd: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl ChordModifiers {
    /// The physical set: `mod` is `cmd` on `macos` and `ios`, else `ctrl`.
    pub fn resolve(self, os: Os) -> Modifiers {
        let apple = is_apple(os);
        Modifiers {
            shift: self.shift,
            alt: self.alt,
            ctrl: self.ctrl || (self.mod_key && !apple),
            cmd: self.cmd || (self.mod_key && apple),
        }
    }

    /// Whether any of `mod`, `cmd`, `ctrl` or `alt` is in the set.
    pub fn has_command(self) -> bool {
        self.mod_key || self.cmd || self.ctrl || self.alt
    }

    fn slot(&mut self, modifier: ChordModifier) -> &mut bool {
        match modifier {
            ChordModifier::Mod => &mut self.mod_key,
            ChordModifier::Cmd => &mut self.cmd,
            ChordModifier::Ctrl => &mut self.ctrl,
            ChordModifier::Alt => &mut self.alt,
            ChordModifier::Shift => &mut self.shift,
        }
    }
}

/// A parsed chord (06 §6.2 `chord`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Chord {
    pub modifiers: ChordModifiers,
    pub key: KeyName,
}

/// Why a chord is malformed (D2108). Spans are byte ranges in the chord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChordError {
    Empty,
    /// An empty part: a leading, doubled or trailing `+`.
    EmptyPart {
        start: usize,
    },
    /// A modifier part that is not `mod`, `cmd`, `ctrl`, `alt` or `shift`.
    /// `suggestion` is the modifier it likely means (`Ctrl` → `ctrl`).
    UnknownModifier {
        start: usize,
        end: usize,
        suggestion: Option<&'static str>,
    },
    /// A modifier written twice.
    RepeatedModifier {
        start: usize,
        end: usize,
        modifier: ChordModifier,
    },
    /// `mod` together with `cmd` or `ctrl`.
    ModWithCmdOrCtrl {
        start: usize,
        end: usize,
    },
    /// A modifier key (`Shift`, `Ctrl`, `Alt`, `Cmd`) as the chord's key.
    ModifierAsKey {
        start: usize,
        end: usize,
    },
    /// The key part is not a key name.
    Key {
        start: usize,
        end: usize,
        error: KeyNameError,
    },
}

/// Parses a chord literal. Modifiers may come in any order (06 §6.2 item 6).
pub fn parse_chord(text: &str, seg: &impl Segmenter, chars: &impl CharData) -> Result<Chord, ChordError> {
    if text.is_empty() {
        return Err(ChordError::Empty);
    }
    let key_start = text.rfind('+').map_or(0, |plus| plus + 1);
    let mut modifiers = ChordModifiers::default();
    let mut start = 0;
    while start < key_start {
        let end = text[start..key_start].find('+').map_or(key_start, |i| start + i);
        let part = &text[start..end];
        if part.is_empty() {
            return Err(ChordError::EmptyPart { start });
        }
        let Some(modifier) = ChordModifier::from_name(part) else {
            let lower = part.to_ascii_lowercase();
            let suggestion = ChordModifier::from_name(&lower).map(|m| match m {
                ChordModifier::Mod => "mod",
                ChordModifier::Cmd => "cmd",
                ChordModifier::Ctrl => "ctrl",
                ChordModifier::Alt => "alt",
                ChordModifier::Shift => "shift",
            });
            return Err(ChordError::UnknownModifier { start, end, suggestion });
        };
        let slot = modifiers.slot(modifier);
        if *slot {
            return Err(ChordError::RepeatedModifier { start, end, modifier });
        }
        *slot = true;
        if modifiers.mod_key && (modifiers.cmd || modifiers.ctrl) {
            return Err(ChordError::ModWithCmdOrCtrl { start, end });
        }
        start = end + 1;
    }
    let key_text = &text[key_start..];
    if key_text.is_empty() {
        return Err(ChordError::EmptyPart { start: key_start });
    }
    let key = parse_key_name(key_text, seg, chars).map_err(|error| ChordError::Key {
        start: key_start,
        end: text.len(),
        error,
    })?;
    if let KeyName::Named(named) = key
        && named.is_modifier()
    {
        return Err(ChordError::ModifierAsKey { start: key_start, end: text.len() });
    }
    Ok(Chord { modifiers, key })
}

/// Whether `name` (an `event.key`) is one of the named keys.
pub fn is_named_key(name: &str) -> bool {
    NamedKey::from_name(name).is_some()
}

/// Whether `name` is `Shift`, `Ctrl`, `Alt` or `Cmd`.
pub fn is_modifier_key(name: &str) -> bool {
    NamedKey::from_name(name).is_some_and(NamedKey::is_modifier)
}

/// `interaction.keyboard.key(name, phase)` against a key input (06 §6.3
/// item 1). `name` `None` matches every key; `ArrowStart` and `ArrowEnd`
/// resolve by the handler thing's `direction`. Modifiers are ignored; a
/// press filter matches auto-repeats.
pub fn key_matches(name: Option<&KeyName>, phase: KeyPhase, input: &KeyInput, direction: Direction) -> bool {
    input.kind == phase && name.is_none_or(|name| name.resolve(direction) == input.key)
}

/// `interaction.keyboard.shortcut(chord)` against a key input (06 §6.3
/// items 2–4). `typing` is whether the focused thing's
/// `content.text.editing` is true.
pub fn shortcut_matches(chord: &Chord, input: &KeyInput, os: Os, direction: Direction, typing: bool) -> bool {
    if input.kind != KeyPhase::Down || chord.modifiers.resolve(os) != input.modifiers {
        return false;
    }
    let command = chord.modifiers.has_command();
    if typing && !command && is_typing_key(&input.key) {
        return false;
    }
    let key = chord.key.resolve(direction);
    key == input.key || (command && !input.key.is_ascii() && key == input.physical)
}

/// The keys a modifier-less chord never matches while typing (06 §6.3
/// item 3): character keys, Space, Enter, Backspace, Delete, arrows, Home,
/// End, PageUp and PageDown.
fn is_typing_key(name: &str) -> bool {
    match NamedKey::from_name(name) {
        None => true,
        Some(key) => matches!(
            key,
            NamedKey::Space
                | NamedKey::Enter
                | NamedKey::Backspace
                | NamedKey::Delete
                | NamedKey::ArrowUp
                | NamedKey::ArrowDown
                | NamedKey::ArrowLeft
                | NamedKey::ArrowRight
                | NamedKey::Home
                | NamedKey::End
                | NamedKey::PageUp
                | NamedKey::PageDown
        ),
    }
}

/// A fixed built-in chord: the chord literal parsed without Unicode data.
fn builtin_chord(modifiers: ChordModifiers, key: &str) -> Chord {
    let key = match NamedKey::from_name(key) {
        Some(named) => KeyName::Named(named),
        None => KeyName::Char(key.to_string()),
    };
    Chord { modifiers, key }
}

fn press_matches(modifiers: ChordModifiers, key: &str, input: &KeyInput, os: Os) -> bool {
    shortcut_matches(&builtin_chord(modifiers, key), input, os, Direction::Ltr, false)
}

const MOD: ChordModifiers =
    ChordModifiers { mod_key: true, cmd: false, ctrl: false, alt: false, shift: false };
const MOD_SHIFT: ChordModifiers =
    ChordModifiers { mod_key: true, cmd: false, ctrl: false, alt: false, shift: true };
const CTRL: ChordModifiers =
    ChordModifiers { mod_key: false, cmd: false, ctrl: true, alt: false, shift: false };
const SHIFT: ChordModifiers =
    ChordModifiers { mod_key: false, cmd: false, ctrl: false, alt: false, shift: true };
const NONE: ChordModifiers =
    ChordModifiers { mod_key: false, cmd: false, ctrl: false, alt: false, shift: false };

/// A history command of the key chain (06 §6.6 step 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HistoryCommand {
    Undo,
    Redo,
}

/// `mod+z`, `mod+shift+z` and, on `windows`, `ctrl+y`. The fixed chords
/// match like a `shortcut`, with the US-QWERTY fallback.
pub fn history_command(input: &KeyInput, os: Os) -> Option<HistoryCommand> {
    if press_matches(MOD, "z", input, os) {
        Some(HistoryCommand::Undo)
    } else if press_matches(MOD_SHIFT, "z", input, os)
        || (os == Os::Windows && press_matches(CTRL, "y", input, os))
    {
        Some(HistoryCommand::Redo)
    } else {
        None
    }
}

/// `mod+c`, `mod+x` and `mod+v` (06 §6.6 step 10).
pub fn clipboard_command(input: &KeyInput, os: Os) -> Option<ClipboardCommand> {
    if press_matches(MOD, "c", input, os) {
        Some(ClipboardCommand::Copy)
    } else if press_matches(MOD, "x", input, os) {
        Some(ClipboardCommand::Cut)
    } else if press_matches(MOD, "v", input, os) {
        Some(ClipboardCommand::Paste)
    } else {
        None
    }
}

/// `mod+a`.
pub fn is_select_all(input: &KeyInput, os: Os) -> bool {
    press_matches(MOD, "a", input, os)
}

/// The direction of Tab traversal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TabDirection {
    Forward,
    Backward,
}

/// Tab and shift+Tab (06 §6.6 step 4); other modifiers do not traverse.
pub fn tab_direction(input: &KeyInput, os: Os) -> Option<TabDirection> {
    if press_matches(NONE, "Tab", input, os) {
        Some(TabDirection::Forward)
    } else if press_matches(SHIFT, "Tab", input, os) {
        Some(TabDirection::Backward)
    } else {
        None
    }
}

/// Menu or shift+F10 (06 §6.6 step 11).
pub fn is_context_key(input: &KeyInput, os: Os) -> bool {
    press_matches(NONE, "Menu", input, os) || press_matches(SHIFT, "F10", input, os)
}

/// Whether a key input is an activation input (06 §4.9 item 1): a press
/// other than Escape and the modifier keys. A release is one when its
/// press was, which the caller knows.
pub fn is_activation_press(input: &KeyInput) -> bool {
    input.kind == KeyPhase::Down && input.key != "Escape" && !is_modifier_key(&input.key)
}

/// Whether a key input sets `responsive.input.modality` to `keyboard`
/// (06 §7.7): a press of anything but a lone modifier key.
pub fn sets_keyboard_modality(input: &KeyInput) -> bool {
    input.kind == KeyPhase::Down && !is_modifier_key(&input.key)
}

/// The `interaction.keyboard.modifiers` readout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ModifierState {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
    pub cmd: bool,
    /// `cmd` on `macos` and `ios`, else `ctrl`.
    pub mod_key: bool,
}

impl ModifierState {
    pub fn new(modifiers: Modifiers, os: Os) -> Self {
        ModifierState {
            shift: modifiers.shift,
            alt: modifiers.alt,
            ctrl: modifiers.ctrl,
            cmd: modifiers.cmd,
            mod_key: if is_apple(os) { modifiers.cmd } else { modifiers.ctrl },
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct HeldKey<I> {
    name: String,
    /// Where the press was dispatched; `None` when it was not.
    target: Option<I>,
}

/// Held keys, modifiers and release routing (06 §5.11, §6.1).
///
/// The runtime calls `key_down` before dispatching a press or auto-repeat,
/// with the thing the press goes to (`None` when the press is not
/// dispatched, such as Escape during a gesture), and `key_up` for a
/// release: it returns the press's thing when the release is dispatched.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyTracker<I> {
    held: Vec<HeldKey<I>>,
    modifiers: Modifiers,
}

impl<I> Default for KeyTracker<I> {
    fn default() -> Self {
        KeyTracker { held: Vec::new(), modifiers: Modifiers::default() }
    }
}

impl<I> KeyTracker<I> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a press or auto-repeat. A repeat of a held key keeps the
    /// first press's entry and target.
    pub fn key_down(&mut self, input: &KeyInput, dispatched_to: Option<I>) {
        self.modifiers = input.modifiers;
        if !self.held.iter().any(|held| held.name == input.key) {
            self.held.push(HeldKey { name: input.key.clone(), target: dispatched_to });
        }
    }

    /// The real target of a held press, before its release is consumed.
    pub fn press_target(&self, name: &str) -> Option<&I> {
        self.held.iter().find(|held| held.name == name).and_then(|held| held.target.as_ref())
    }

    /// Records a release. Returns the thing the matching press went to;
    /// `None` means the release is not dispatched (its press never was).
    /// When the returned thing can no longer receive events the release
    /// goes to the focused thing or the top layer's root (06 §6.1).
    pub fn key_up(&mut self, input: &KeyInput) -> Option<I> {
        self.modifiers = input.modifiers;
        let index = self.held.iter().position(|held| held.name == input.key)?;
        self.held.remove(index).target
    }

    /// Records the modifiers another input (pointer, wheel) carries.
    pub fn set_modifiers(&mut self, modifiers: Modifiers) {
        self.modifiers = modifiers;
    }

    /// The window lost system focus: nothing is held any more and no
    /// release is dispatched for what was (06 §5.11 item 2).
    pub fn window_blur(&mut self) {
        self.held.clear();
        self.modifiers = Modifiers::default();
    }

    /// The `interaction.keyboard.held` readout, in press order.
    pub fn held(&self) -> impl Iterator<Item = &str> {
        self.held.iter().map(|held| held.name.as_str())
    }

    pub fn is_held(&self, name: &str) -> bool {
        self.held.iter().any(|held| held.name == name)
    }

    /// The physical modifiers of the last input.
    pub fn modifiers(&self) -> Modifiers {
        self.modifiers
    }

    /// The `interaction.keyboard.modifiers` readout.
    pub fn modifier_state(&self, os: Os) -> ModifierState {
        ModifierState::new(self.modifiers, os)
    }
}

/// What an activation key press does (06 §6.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActivationPress {
    None,
    /// Enter: apply the key's selection effect when the focused thing is a
    /// selectable item, then queue a `click` with `type: keyboard` to it as
    /// a follow-up task. The key is consumed.
    Click,
    /// Space: apply the selection effect and arm the focused thing
    /// (`SpaceActivation::arm`). The key is consumed.
    Arm,
}

/// The activation keys' press rule (06 §6.7 items 1–3, 7). `focused_*`
/// describe the focused thing F: a text input (`input.type` set) and a
/// scroller (`scroll.scrollable`) take no activation keys.
pub fn activation_press(
    input: &KeyInput,
    shell: ShellKind,
    focused_is_text_input: bool,
    focused_is_scroller: bool,
) -> ActivationPress {
    let m = input.modifiers;
    if input.kind != KeyPhase::Down
        || input.repeat
        || m.cmd
        || m.ctrl
        || m.alt
        || focused_is_text_input
        || focused_is_scroller
    {
        return ActivationPress::None;
    }
    match (input.key.as_str(), shell) {
        ("Enter", ShellKind::Web) => ActivationPress::Click,
        ("Space", _) => ActivationPress::Arm,
        _ => ActivationPress::None,
    }
}

/// The Space activation arming (06 §6.7 item 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SpaceActivation<I> {
    armed: Option<I>,
}

impl<I: Copy + PartialEq> SpaceActivation<I> {
    pub fn new() -> Self {
        SpaceActivation { armed: None }
    }

    pub fn arm(&mut self, thing: I) {
        self.armed = Some(thing);
    }

    pub fn armed(&self) -> Option<I> {
        self.armed
    }

    /// A Space release. Returns the thing to send a keyboard `click` to as
    /// a follow-up task: the armed thing, when the release was not
    /// prevented and the thing is still focused, mounted and enabled
    /// (`receivable`). Arming always ends.
    pub fn release(
        &mut self,
        prevented: bool,
        focused: Option<I>,
        receivable: impl Fn(I) -> bool,
    ) -> Option<I> {
        let armed = self.armed.take()?;
        (!prevented && focused == Some(armed) && receivable(armed)).then_some(armed)
    }

    /// Focus moved: arming ends when it leaves the armed thing.
    pub fn focus_changed(&mut self, focused: Option<I>) {
        if self.armed.is_some() && self.armed != focused {
            self.armed = None;
        }
    }

    /// The window lost system focus.
    pub fn window_blur(&mut self) {
        self.armed = None;
    }
}

#[cfg(test)]
impl<I> KeyTracker<I> {
    pub(crate) fn oracle_snapshot(
        &self,
        target: &mut impl FnMut(&I) -> crate::runtime::OracleValue,
    ) -> crate::runtime::OracleValue {
        use crate::runtime::oracle::{optional, record, sequence, text};
        record([
            (
                "held",
                sequence(self.held.iter().map(|h| {
                    record([("name", text(&h.name)), ("target", optional(h.target.as_ref(), &mut *target))])
                })),
            ),
            ("modifiers", crate::engine::oracle::modifiers(self.modifiers)),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::FakeUnicode;
    use super::*;

    fn chord(text: &str) -> Result<Chord, ChordError> {
        parse_chord(text, &FakeUnicode, &FakeUnicode)
    }

    fn key(name: &str) -> Result<KeyName, KeyNameError> {
        parse_key_name(name, &FakeUnicode, &FakeUnicode)
    }

    fn press(key: &str, physical: &str, modifiers: Modifiers) -> KeyInput {
        KeyInput {
            kind: KeyPhase::Down,
            key: key.to_string(),
            physical: physical.to_string(),
            text: None,
            repeat: false,
            modifiers,
            clipboard: None,
        }
    }

    fn mods(shift: bool, alt: bool, ctrl: bool, cmd: bool) -> Modifiers {
        Modifiers { shift, alt, ctrl, cmd }
    }

    const PLAIN: Modifiers = Modifiers { shift: false, alt: false, ctrl: false, cmd: false };

    #[test]
    fn named_keys_round_trip() {
        for (key, name) in NAMED_KEYS {
            assert_eq!(NamedKey::from_name(name), Some(key));
            assert_eq!(key.name(), name);
        }
        assert_eq!(NamedKey::from_name("enter"), None);
        assert_eq!(NamedKey::from_name("F13"), None);
        assert!(NamedKey::Cmd.is_modifier() && !NamedKey::Menu.is_modifier());
    }

    #[test]
    fn key_names_parse() {
        assert_eq!(key("Enter"), Ok(KeyName::Named(NamedKey::Enter)));
        assert_eq!(key("plus"), Ok(KeyName::Plus));
        assert_eq!(key("a"), Ok(KeyName::Char("a".into())));
        assert_eq!(key("ö"), Ok(KeyName::Char("ö".into())));
        assert_eq!(key("e\u{301}"), Ok(KeyName::Char("e\u{301}".into())));
        assert_eq!(key("1"), Ok(KeyName::Char("1".into())));
        assert_eq!(key(""), Err(KeyNameError::Empty));
        assert_eq!(key("+"), Err(KeyNameError::PlusSign));
        assert_eq!(key(" "), Err(KeyNameError::Whitespace));
        assert_eq!(key("ab"), Err(KeyNameError::NotOneGrapheme));
        assert_eq!(key("enter"), Err(KeyNameError::NotOneGrapheme));
        assert_eq!(key("A"), Err(KeyNameError::NotLowercase { lowercase: "a".into() }));
        assert_eq!(key("Ж"), Err(KeyNameError::NotLowercase { lowercase: "ж".into() }));
    }

    #[test]
    fn chords_parse_in_any_order() {
        let parsed = chord("shift+mod+z").unwrap();
        assert!(parsed.modifiers.mod_key && parsed.modifiers.shift);
        assert_eq!(parsed.key, KeyName::Char("z".into()));
        assert_eq!(chord("alt+ctrl+ArrowStart").unwrap().key, KeyName::Named(NamedKey::ArrowStart));
        assert_eq!(chord("Escape").unwrap().modifiers, ChordModifiers::default());
        assert_eq!(chord("ctrl+plus").unwrap().key, KeyName::Plus);
        assert_eq!(chord("shift+Menu").unwrap().key, KeyName::Named(NamedKey::Menu));
    }

    #[test]
    fn chord_errors_are_precise() {
        assert_eq!(chord(""), Err(ChordError::Empty));
        assert_eq!(chord("ctrl+"), Err(ChordError::EmptyPart { start: 5 }));
        assert_eq!(chord("+a"), Err(ChordError::EmptyPart { start: 0 }));
        assert_eq!(chord("ctrl++"), Err(ChordError::EmptyPart { start: 5 }));
        assert_eq!(chord("ctrl++a"), Err(ChordError::EmptyPart { start: 5 }));
        assert_eq!(
            chord("Ctrl+a"),
            Err(ChordError::UnknownModifier { start: 0, end: 4, suggestion: Some("ctrl") })
        );
        assert_eq!(chord("x+a"), Err(ChordError::UnknownModifier { start: 0, end: 1, suggestion: None }));
        assert_eq!(
            chord("alt+shift+alt+a"),
            Err(ChordError::RepeatedModifier { start: 10, end: 13, modifier: ChordModifier::Alt })
        );
        assert_eq!(chord("mod+cmd+a"), Err(ChordError::ModWithCmdOrCtrl { start: 4, end: 7 }));
        assert_eq!(chord("ctrl+mod+a"), Err(ChordError::ModWithCmdOrCtrl { start: 5, end: 8 }));
        assert_eq!(chord("ctrl+Shift"), Err(ChordError::ModifierAsKey { start: 5, end: 10 }));
        assert_eq!(chord("Cmd"), Err(ChordError::ModifierAsKey { start: 0, end: 3 }));
        assert_eq!(
            chord("mod+Z"),
            Err(ChordError::Key {
                start: 4,
                end: 5,
                error: KeyNameError::NotLowercase { lowercase: "z".into() }
            })
        );
        assert!(chord("mod+alt").is_err());
    }

    #[test]
    fn mod_resolves_by_platform() {
        let parsed = chord("mod+s").unwrap();
        assert_eq!(parsed.modifiers.resolve(Os::Macos), mods(false, false, false, true));
        assert_eq!(parsed.modifiers.resolve(Os::Ios), mods(false, false, false, true));
        assert_eq!(parsed.modifiers.resolve(Os::Windows), mods(false, false, true, false));
        assert_eq!(parsed.modifiers.resolve(Os::Linux), mods(false, false, true, false));
    }

    #[test]
    fn key_filter_matching() {
        let enter = KeyName::Named(NamedKey::Enter);
        let mut input = press("Enter", "Enter", mods(true, false, true, false));
        assert!(key_matches(Some(&enter), KeyPhase::Down, &input, Direction::Ltr));
        assert!(key_matches(None, KeyPhase::Down, &input, Direction::Ltr));
        assert!(!key_matches(Some(&enter), KeyPhase::Up, &input, Direction::Ltr));
        input.repeat = true;
        assert!(key_matches(Some(&enter), KeyPhase::Down, &input, Direction::Ltr));
        let start = KeyName::Named(NamedKey::ArrowStart);
        let left = press("ArrowLeft", "ArrowLeft", PLAIN);
        assert!(key_matches(Some(&start), KeyPhase::Down, &left, Direction::Ltr));
        assert!(!key_matches(Some(&start), KeyPhase::Down, &left, Direction::Rtl));
        let end = KeyName::Named(NamedKey::ArrowEnd);
        assert!(key_matches(Some(&end), KeyPhase::Down, &left, Direction::Rtl));
    }

    #[test]
    fn shortcut_matches_exact_modifier_sets() {
        let save = chord("mod+s").unwrap();
        let cmd_s = press("s", "s", mods(false, false, false, true));
        assert!(shortcut_matches(&save, &cmd_s, Os::Macos, Direction::Ltr, false));
        assert!(!shortcut_matches(&save, &cmd_s, Os::Windows, Direction::Ltr, false));
        let cmd_shift_s = press("s", "s", mods(true, false, false, true));
        assert!(!shortcut_matches(&save, &cmd_shift_s, Os::Macos, Direction::Ltr, false));
        let mut release = cmd_s.clone();
        release.kind = KeyPhase::Up;
        assert!(!shortcut_matches(&save, &release, Os::Macos, Direction::Ltr, false));
        let redo = chord("mod+shift+z").unwrap();
        assert!(shortcut_matches(
            &redo,
            &press("z", "z", mods(true, false, false, true)),
            Os::Macos,
            Direction::Ltr,
            false
        ));
    }

    #[test]
    fn shortcut_falls_back_to_the_physical_key() {
        let undo = chord("mod+z").unwrap();
        let cyrillic = press("я", "z", mods(false, false, true, false));
        assert!(shortcut_matches(&undo, &cyrillic, Os::Linux, Direction::Ltr, false));
        let bare = chord("z").unwrap();
        assert!(!shortcut_matches(&bare, &press("я", "z", PLAIN), Os::Linux, Direction::Ltr, false));
        let ascii_other_key = press("y", "z", mods(false, false, true, false));
        assert!(!shortcut_matches(&undo, &ascii_other_key, Os::Linux, Direction::Ltr, false));
    }

    #[test]
    fn typing_blocks_modifierless_chords() {
        let a = chord("a").unwrap();
        let input = press("a", "a", PLAIN);
        assert!(shortcut_matches(&a, &input, Os::Linux, Direction::Ltr, false));
        assert!(!shortcut_matches(&a, &input, Os::Linux, Direction::Ltr, true));
        let shift_enter = chord("shift+Enter").unwrap();
        let input = press("Enter", "Enter", mods(true, false, false, false));
        assert!(!shortcut_matches(&shift_enter, &input, Os::Linux, Direction::Ltr, true));
        let escape = chord("Escape").unwrap();
        assert!(shortcut_matches(
            &escape,
            &press("Escape", "Escape", PLAIN),
            Os::Linux,
            Direction::Ltr,
            true
        ));
        let f2 = chord("F2").unwrap();
        assert!(shortcut_matches(&f2, &press("F2", "F2", PLAIN), Os::Linux, Direction::Ltr, true));
        let alt_a = chord("alt+a").unwrap();
        let input = press("a", "a", mods(false, true, false, false));
        assert!(shortcut_matches(&alt_a, &input, Os::Linux, Direction::Ltr, true));
    }

    #[test]
    fn altgr_presses_match_only_without_ctrl_and_alt() {
        // AltGr+q on a German layout produces "@" and reports no modifiers.
        let input = press("q", "q", PLAIN);
        assert!(shortcut_matches(&chord("q").unwrap(), &input, Os::Windows, Direction::Ltr, false));
        assert!(!shortcut_matches(&chord("ctrl+alt+q").unwrap(), &input, Os::Windows, Direction::Ltr, false));
    }

    #[test]
    fn shortcut_arrow_start_resolves() {
        let start = chord("alt+ArrowStart").unwrap();
        let right = press("ArrowRight", "ArrowRight", mods(false, true, false, false));
        assert!(shortcut_matches(&start, &right, Os::Linux, Direction::Rtl, false));
        assert!(!shortcut_matches(&start, &right, Os::Linux, Direction::Ltr, false));
    }

    #[test]
    fn builtin_chords() {
        let ctrl = mods(false, false, true, false);
        let cmd = mods(false, false, false, true);
        assert_eq!(history_command(&press("z", "z", ctrl), Os::Windows), Some(HistoryCommand::Undo));
        assert_eq!(
            history_command(&press("z", "z", mods(true, false, true, false)), Os::Linux),
            Some(HistoryCommand::Redo)
        );
        assert_eq!(history_command(&press("y", "y", ctrl), Os::Windows), Some(HistoryCommand::Redo));
        assert_eq!(history_command(&press("y", "y", ctrl), Os::Linux), None);
        assert_eq!(history_command(&press("z", "z", ctrl), Os::Macos), None);
        assert_eq!(clipboard_command(&press("c", "c", cmd), Os::Macos), Some(ClipboardCommand::Copy));
        assert_eq!(clipboard_command(&press("x", "x", ctrl), Os::Linux), Some(ClipboardCommand::Cut));
        assert_eq!(clipboard_command(&press("м", "v", ctrl), Os::Linux), Some(ClipboardCommand::Paste));
        assert_eq!(clipboard_command(&press("v", "v", mods(true, false, true, false)), Os::Linux), None);
        assert!(is_select_all(&press("a", "a", cmd), Os::Ios));
        assert_eq!(tab_direction(&press("Tab", "Tab", PLAIN), Os::Linux), Some(TabDirection::Forward));
        assert_eq!(
            tab_direction(&press("Tab", "Tab", mods(true, false, false, false)), Os::Linux),
            Some(TabDirection::Backward)
        );
        assert_eq!(tab_direction(&press("Tab", "Tab", ctrl), Os::Linux), None);
        assert!(is_context_key(&press("Menu", "Menu", PLAIN), Os::Linux));
        assert!(is_context_key(&press("F10", "F10", mods(true, false, false, false)), Os::Linux));
        assert!(!is_context_key(&press("F10", "F10", PLAIN), Os::Linux));
    }

    #[test]
    fn activation_classes() {
        assert!(is_activation_press(&press("a", "a", PLAIN)));
        assert!(!is_activation_press(&press("Escape", "Escape", PLAIN)));
        assert!(!is_activation_press(&press("Shift", "Shift", PLAIN)));
        assert!(!sets_keyboard_modality(&press("Ctrl", "Ctrl", PLAIN)));
        assert!(sets_keyboard_modality(&press("Escape", "Escape", PLAIN)));
    }

    #[test]
    fn tracker_holds_keys_and_routes_releases() {
        let mut tracker: KeyTracker<u32> = KeyTracker::new();
        let shift = mods(true, false, false, false);
        tracker.key_down(&press("Shift", "Shift", shift), Some(1));
        let mut a = press("a", "a", shift);
        tracker.key_down(&a, Some(2));
        a.repeat = true;
        tracker.key_down(&a, Some(3));
        assert_eq!(tracker.held().collect::<Vec<_>>(), ["Shift", "a"]);
        assert!(tracker.modifier_state(Os::Linux).shift);
        tracker.key_down(&press("Escape", "Escape", shift), None);
        let mut up = a.clone();
        up.kind = KeyPhase::Up;
        assert_eq!(tracker.key_up(&up), Some(2));
        assert_eq!(tracker.key_up(&up), None);
        let mut escape_up = press("Escape", "Escape", shift);
        escape_up.kind = KeyPhase::Up;
        assert_eq!(tracker.key_up(&escape_up), None);
        assert!(tracker.is_held("Shift"));
        tracker.window_blur();
        assert_eq!(tracker.held().count(), 0);
        assert_eq!(tracker.modifiers(), PLAIN);
        let mut shift_up = press("Shift", "Shift", PLAIN);
        shift_up.kind = KeyPhase::Up;
        assert_eq!(tracker.key_up(&shift_up), None);
    }

    #[test]
    fn modifier_state_mod_follows_platform() {
        let state = ModifierState::new(mods(false, false, false, true), Os::Macos);
        assert!(state.mod_key && state.cmd);
        let state = ModifierState::new(mods(false, false, false, true), Os::Windows);
        assert!(!state.mod_key);
    }

    #[test]
    fn activation_keys_follow_the_shell() {
        let enter = press("Enter", "Enter", PLAIN);
        let space = press("Space", "Space", PLAIN);
        assert_eq!(activation_press(&enter, ShellKind::Web, false, false), ActivationPress::Click);
        assert_eq!(activation_press(&enter, ShellKind::Native, false, false), ActivationPress::None);
        assert_eq!(activation_press(&space, ShellKind::Native, false, false), ActivationPress::Arm);
        assert_eq!(activation_press(&space, ShellKind::Web, true, false), ActivationPress::None);
        assert_eq!(activation_press(&space, ShellKind::Web, false, true), ActivationPress::None);
        let shift_enter = press("Enter", "Enter", mods(true, false, false, false));
        assert_eq!(activation_press(&shift_enter, ShellKind::Web, false, false), ActivationPress::Click);
        let ctrl_enter = press("Enter", "Enter", mods(false, false, true, false));
        assert_eq!(activation_press(&ctrl_enter, ShellKind::Web, false, false), ActivationPress::None);
        let mut repeat = space.clone();
        repeat.repeat = true;
        assert_eq!(activation_press(&repeat, ShellKind::Web, false, false), ActivationPress::None);
    }

    #[test]
    fn space_activation_arms_and_clicks_on_release() {
        let mut space: SpaceActivation<u32> = SpaceActivation::new();
        space.arm(4);
        assert_eq!(space.release(false, Some(4), |_| true), Some(4));
        assert_eq!(space.armed(), None);
        space.arm(4);
        assert_eq!(space.release(true, Some(4), |_| true), None);
        space.arm(4);
        assert_eq!(space.release(false, Some(5), |_| true), None);
        space.arm(4);
        assert_eq!(space.release(false, Some(4), |_| false), None);
        space.arm(4);
        space.focus_changed(Some(4));
        assert_eq!(space.armed(), Some(4));
        space.focus_changed(None);
        assert_eq!(space.release(false, Some(4), |_| true), None);
        space.arm(4);
        space.window_blur();
        assert_eq!(space.armed(), None);
    }
}
