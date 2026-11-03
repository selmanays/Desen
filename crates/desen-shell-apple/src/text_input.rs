//! The text-input session (09 §6) as Apple's input systems see it: the
//! document an `NSTextInputClient` (AppKit) or a `UITextInput` (UIKit)
//! answers for, and the text events and key inputs its calls become.
//!
//! - The document is the session's value with the preedit in place, as
//!   the core sends it; its ranges are in UTF-16 units, the frameworks',
//!   and the events' are in code points (09 §6.1 item 3).
//! - Between a call and the core's next session the document follows the
//!   call, as a text field would; each session then replaces it, since it
//!   holds every event sent before its tick.
//! - A key press goes through the input method. What it does with the
//!   press decides what the core gets (09 §6.3): text it inserts is the
//!   press's `key` input with that text, all of it in one input, which
//!   waits until the press ends; a command (a caret key, Delete, Return)
//!   is the `key` input without text; a press the composition consumes
//!   is never sent, and composing is `compose`, `compose-end`
//!   and `compose-cancel`. A press that ends a composition and that the
//!   input method then passes on (Korean input methods do, with the caret
//!   keys, Tab and Space) goes after `compose-end`, except Enter, which
//!   is the composition's (item 3). Text it inserts or replaces outside a
//!   press (dictation, the character viewer) is `insert` and `replace`.

#![forbid(unsafe_code)]

use desen_core::unicode::{GeneralCategory, general_category, grapheme_boundaries};
use desen_frame::{
    DeleteDirection, DeleteUnit, InputKind, KeyInput, Rect, TextEvent, TextInputPhase, TextInputSession,
    TextRange,
};

/// The function-key characters of Apple's key events (AppKit's
/// `NSUpArrowFunctionKey` and the rest):
/// Unicode's private use area from U+F700.
fn is_function_key_char(c: char) -> bool {
    ('\u{F700}'..='\u{F8FF}').contains(&c)
}

/// A character a key press types: not a control character and not one of
/// Apple's function-key characters.
pub fn is_typed(c: char) -> bool {
    general_category(c) != GeneralCategory::Cc && !is_function_key_char(c)
}

/// Text a key press types: at least one character, none a control or
/// function-key character.
pub fn types_text(text: &str) -> bool {
    !text.is_empty() && text.chars().all(is_typed)
}

/// A range of UTF-16 units: `NSRange`, `start <= end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Range16 {
    pub start: usize,
    pub end: usize,
}

impl Range16 {
    pub fn new(start: usize, end: usize) -> Range16 {
        Range16 { start: start.min(end), end: start.max(end) }
    }

    pub fn caret(at: usize) -> Range16 {
        Range16 { start: at, end: at }
    }

    pub fn len(self) -> usize {
        self.end - self.start
    }

    pub fn is_empty(self) -> bool {
        self.start == self.end
    }
}

/// The UTF-16 offset of code point `cp` in `text`, at most its length.
pub fn utf16_offset(text: &str, cp: u32) -> usize {
    text.chars().take(cp as usize).map(char::len_utf16).sum()
}

/// The code points before UTF-16 offset `units` in `text`; an offset
/// inside a surrogate pair counts the pair's code point out.
pub fn code_points(text: &str, units: usize) -> u32 {
    let mut seen = 0;
    let mut count = 0u32;
    for c in text.chars() {
        seen += c.len_utf16();
        if seen > units {
            break;
        }
        count += 1;
    }
    count
}

/// The byte offset of UTF-16 offset `units` in `text`, rounded down to a
/// character boundary and at most its length.
fn byte_offset(text: &str, units: usize) -> usize {
    let mut seen = 0;
    for (at, c) in text.char_indices() {
        seen += c.len_utf16();
        if seen > units {
            return at;
        }
    }
    text.len()
}

/// One focus of a text input ([`TextInputClient::ticket`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ticket(pub u64);

/// What applying a session asks of the platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Applied {
    /// The input method's composition is over: the core ended it (a
    /// `reset`, 09 §6.1 item 5), or the session closed while it ran.
    pub discard: bool,
    /// Whether the input method takes part changed: the input context
    /// appears or goes.
    pub context_changed: bool,
    /// The document, its selection or the caret changed.
    pub changed: bool,
}

/// What a session would change in the client ([`TextInputClient::change`]):
/// what taking it asks of the platform, and whether the text or the
/// selection (with the composition) the platform reads would differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Change {
    pub applied: Applied,
    pub text: bool,
    pub selection: bool,
}

/// A press while the input method has it.
#[derive(Debug, Clone, PartialEq)]
struct Press {
    /// The press's `key` input with the text it types on its own; `None`
    /// for a key the shell never sends.
    input: Option<KeyInput>,
    /// The input method passed the press on, typing with it or sending it
    /// as a command: its `key` input goes, held until the press ends so
    /// that it carries everything the press typed.
    due: bool,
    /// What the press typed: the input method's plain insertions, joined
    /// (09 §6.3 item 1).
    typed: String,
    /// The `key` input that went, if one did.
    sent: Option<KeyInput>,
    /// The press took part in a composition: one ran when it began, or
    /// the input method composed or rewrote text with it.
    composed: bool,
    /// The input method answered the press at all.
    answered: bool,
}

impl Press {
    /// Enter during a composition belongs to it (09 §6.3 item 3): once it
    /// ended the composition, nothing the input method passes on goes.
    fn is_the_compositions_enter(&self) -> bool {
        self.composed && self.input.as_ref().is_some_and(|input| input.key == "Enter")
    }

    /// Whether what the input method passes on is the press's `key`
    /// input: a key the shell sends, whose input has not gone yet, and not
    /// the composition's Enter.
    fn passes_on(&self) -> bool {
        self.input.is_some() && self.sent.is_none() && !self.is_the_compositions_enter()
    }

    /// The press's `key` input with what it typed, when it is due; once.
    fn take_due(&mut self) -> Option<KeyInput> {
        if !std::mem::take(&mut self.due) {
            return None;
        }
        let typed = std::mem::take(&mut self.typed);
        let input = KeyInput { text: (!typed.is_empty()).then_some(typed), ..self.input.clone()? };
        self.sent = Some(input.clone());
        Some(input)
    }
}

/// What a press became once the input method was done with it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pressed {
    /// Inputs still to send: the press's `key` input, held while the
    /// input method had the press, or the press on its own when the input
    /// method did nothing with it.
    pub inputs: Vec<InputKind>,
    /// The `key` input of the press that went, so its release goes too.
    pub sent: Option<KeyInput>,
}

/// The document of the focused text input and the press in progress.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextInputClient {
    session: Option<TextInputSession>,
    /// Which focus the open session is: a new one with each `open`, and
    /// with each `close`; the session's updates keep it.
    generation: u64,
    /// The value with the preedit in place.
    text: String,
    selection: Range16,
    marked: Option<Range16>,
    press: Option<Press>,
    /// The platform is telling the input method that its composition is
    /// over ([`Applied::discard`]). What the input method does meanwhile,
    /// committing what it had for one, belongs to a composition the core
    /// already ended, and is not heard.
    discarding: bool,
}

/// Whether the input method takes part in `session`: one the user can
/// edit and that is not secure. A secure input takes no input method
/// (schema/03 I8); a readonly one takes keys but no text.
fn takes_input_method(session: &TextInputSession) -> bool {
    session.editable && !session.readonly && !session.secure
}

/// A session's selection and composition in UTF-16 units of its value; a
/// reset leaves no composition.
fn ranges(session: &TextInputSession) -> (Range16, Option<Range16>) {
    let value = &session.value;
    let range = |r: TextRange| Range16::new(utf16_offset(value, r.start), utf16_offset(value, r.end));
    (range(session.selection), if session.reset { None } else { session.preedit.map(range) })
}

impl TextInputClient {
    pub fn new() -> Self {
        TextInputClient::default()
    }

    /// The open session, if a text input has focus.
    pub fn session(&self) -> Option<&TextInputSession> {
        self.session.as_ref()
    }

    /// Whether the input method takes part in the open session
    /// ([`takes_input_method`]).
    pub fn uses_input_method(&self) -> bool {
        self.session.as_ref().is_some_and(takes_input_method)
    }

    /// Whether a secure session is open (09 §6.1 item 6).
    pub fn secure(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.secure)
    }

    /// The session ends, as the core's `Close` ends it: its tickets are no
    /// longer redeemed, and the next open is a newer focus, so an older
    /// ticket never comes back. A running press is kept, as at any close.
    pub fn close(&mut self) -> Applied {
        let applied = self.closing().applied;
        *self = TextInputClient {
            press: self.press.take(),
            generation: self.generation + 1,
            ..TextInputClient::default()
        };
        applied
    }

    /// What a close changes: an open document goes, with its text, its
    /// selection (the platform reads none after) and a composition, and
    /// the input method if it took part. With none open, nothing goes.
    fn closing(&self) -> Change {
        let discard = self.marked.is_some();
        Change {
            applied: Applied { discard, context_changed: self.uses_input_method(), changed: true },
            text: discard || !self.text.is_empty(),
            selection: discard || self.session.is_some(),
        }
    }

    /// The view's end: the session ends as at a close, and a press still
    /// running is dropped, so nothing comes of it. (The core's `Close`
    /// keeps the press, whose key still goes up.)
    pub fn end(&mut self) -> Applied {
        let applied = self.close();
        self.press = None;
        applied
    }

    /// Takes a session request from the core.
    pub fn apply(&mut self, session: &TextInputSession) -> Applied {
        if session.phase == TextInputPhase::Close {
            return self.close();
        }
        let applied = self.change(session).applied;
        if session.phase == TextInputPhase::Open {
            self.generation += 1;
        }
        let (selection, marked) = ranges(session);
        self.text = session.value.clone();
        self.selection = selection;
        self.marked = marked;
        self.session = Some(session.clone());
        applied
    }

    /// What taking `session` would change, without taking it: a platform
    /// that hears of a change before it is made asks this first, and
    /// [`TextInputClient::apply`] reckons the same way. The text and the
    /// selection are compared with the document as the platform reads it
    /// now, which its own edits may have moved past the core's last
    /// session.
    pub fn change(&self, session: &TextInputSession) -> Change {
        if session.phase == TextInputPhase::Close {
            return self.closing();
        }
        let (selection, marked) = ranges(session);
        // A composition the core no longer shows is over, whether or not
        // it said so with `reset`.
        let discard = self.marked.is_some() && (session.reset || session.preedit.is_none());
        let same = self
            .session
            .as_ref()
            .is_some_and(|s| TextInputSession { phase: session.phase, ..s.clone() } == *session);
        let context_changed = self.uses_input_method() != takes_input_method(session);
        Change {
            applied: Applied { discard, context_changed, changed: !same || discard },
            text: discard || self.text != session.value,
            // A document that opens is a new selection, even an empty one.
            selection: self.session.is_none() || self.selection != selection || self.marked != marked,
        }
    }

    /// A ticket for what arrives later for the open session, such as text
    /// the platform loads for a paste; `None` without a session.
    pub fn ticket(&self) -> Option<Ticket> {
        self.session.as_ref().map(|_| Ticket(self.generation))
    }

    /// Whether `ticket` is for the session open now: no `close` or `open`
    /// came since it was taken. The core decides what a paste does in it.
    pub fn redeems(&self, ticket: Ticket) -> bool {
        self.session.is_some() && ticket.0 == self.generation
    }

    /// Whether the platform is telling the input method to drop its
    /// composition: set around `discardMarkedText`.
    pub fn set_discarding(&mut self, discarding: bool) {
        self.discarding = discarding;
    }

    /// The caret box in logical window px.
    pub fn caret(&self) -> Option<Rect> {
        self.session.as_ref().map(|s| s.caret)
    }

    /// `selectedRange`; `None` without a session.
    pub fn selected_range(&self) -> Option<Range16> {
        self.session.as_ref().map(|_| self.selection)
    }

    /// `markedRange`; `None` without a composition.
    pub fn marked_range(&self) -> Option<Range16> {
        self.marked
    }

    /// The document's length in UTF-16 units.
    pub fn len16(&self) -> usize {
        self.text.encode_utf16().count()
    }

    /// `attributedSubstringForProposedRange:actualRange:`: the text of
    /// `range` clamped to the document, and the range it is. A secure
    /// input shows nothing.
    pub fn substring(&self, range: Range16) -> Option<(String, Range16)> {
        if self.session.is_none() || self.secure() {
            return None;
        }
        let len = self.len16();
        let start = range.start.min(len);
        let end = range.end.clamp(start, len);
        let (a, b) = (byte_offset(&self.text, start), byte_offset(&self.text, end));
        let text = self.text[a..b].to_string();
        let start = self.text[..a].encode_utf16().count();
        Some((text.clone(), Range16 { start, end: start + text.encode_utf16().count() }))
    }

    /// A press goes to the input method; `input` is its `key` input with
    /// the text it types on its own, `None` for a key never sent.
    pub fn begin_press(&mut self, input: Option<KeyInput>) {
        self.press = Some(Press {
            input,
            due: false,
            typed: String::new(),
            sent: None,
            composed: self.marked.is_some(),
            answered: false,
        });
    }

    /// The input method is done with the press: the press's `key` input
    /// goes if the input method passed the press on. When it answered
    /// nothing (an input context that is not active does not) and nothing
    /// was composing, the press goes as it is.
    pub fn end_press(&mut self) -> Pressed {
        let Some(mut press) = self.press.take() else { return Pressed::default() };
        if let Some(input) = press.take_due() {
            return Pressed { inputs: vec![InputKind::Key(input.clone())], sent: Some(input) };
        }
        if press.answered || press.composed || press.sent.is_some() {
            return Pressed { inputs: Vec::new(), sent: press.sent };
        }
        match press.input {
            Some(input) => {
                if let Some(text) = input.text.as_deref() {
                    self.replace_selection(text);
                }
                Pressed { inputs: vec![InputKind::Key(input.clone())], sent: Some(input) }
            }
            None => Pressed::default(),
        }
    }

    /// `insertText:replacementRange:`. Plain text during a press is the
    /// press's: it goes with the press's `key` input when the press ends.
    /// Text with no press, or after the press's `key` input went (a press
    /// that typed before a composition it started), is `insert`.
    pub fn insert_text(&mut self, text: &str, replacement: Option<Range16>) -> Vec<InputKind> {
        if self.discarding {
            return Vec::new();
        }
        if let Some(marked) = self.marked.take() {
            let mut inputs = self.compose_with_press();
            let inserted = self.splice(marked, text);
            self.selection = Range16::caret(inserted.end);
            inputs.push(InputKind::Text(TextEvent::ComposeEnd { text: text.into() }));
            return inputs;
        }
        if let Some(range) = replacement.filter(|r| *r != self.selection) {
            let mut inputs = self.compose_with_press();
            let event = TextEvent::Replace { range: self.code_point_range(range), text: text.into() };
            let replaced = self.splice(range, text);
            self.selection = Range16::caret(replaced.end);
            inputs.push(InputKind::Text(event));
            return inputs;
        }
        if let Some(press) = self.press.as_mut() {
            press.answered = true;
            if press.is_the_compositions_enter() {
                return Vec::new();
            }
            if press.passes_on() {
                press.due = true;
                // Control characters are no text: the key goes without.
                if types_text(text) {
                    press.typed.push_str(text);
                    self.replace_selection(text);
                }
                return Vec::new();
            }
        }
        self.replace_selection(text);
        vec![InputKind::Text(TextEvent::Insert { text: text.into() })]
    }

    /// `setMarkedText:selectedRange:replacementRange:`: `selected` is in
    /// UTF-16 units of `text`; the caret goes to its end.
    pub fn set_marked_text(
        &mut self,
        text: &str,
        selected: Range16,
        replacement: Option<Range16>,
    ) -> Vec<InputKind> {
        if self.discarding {
            return Vec::new();
        }
        if text.is_empty() {
            let Some(marked) = self.marked.take() else {
                if let Some(press) = self.press.as_mut() {
                    press.answered = true;
                }
                return Vec::new();
            };
            let mut events = self.compose_with_press();
            let removed = self.splice(marked, "");
            self.selection = Range16::caret(removed.start);
            events.push(InputKind::Text(TextEvent::ComposeCancel));
            return events;
        }
        let mut events = self.compose_with_press();
        let target = match self.marked {
            Some(marked) => marked,
            None => match replacement.filter(|r| *r != self.selection) {
                // The input method composes over other text (reconversion):
                // that text is selected first, and the composition
                // replaces the selection (09 §6.2).
                Some(range) => {
                    events.push(InputKind::Text(TextEvent::Select { range: self.code_point_range(range) }));
                    range
                }
                None => self.selection,
            },
        };
        let len = text.encode_utf16().count();
        let caret = selected.end.min(len);
        events.push(InputKind::Text(TextEvent::Compose {
            text: text.into(),
            cursor: code_points(text, caret),
        }));
        let marked = self.splice(target, text);
        self.marked = Some(marked);
        self.selection = Range16::new(marked.start + selected.start.min(len), marked.start + caret);
        events
    }

    /// `unmarkText`: the composition is committed as it stands.
    pub fn unmark_text(&mut self) -> Vec<InputKind> {
        if self.discarding {
            return Vec::new();
        }
        let Some(marked) = self.marked.take() else { return Vec::new() };
        let mut events = self.compose_with_press();
        self.selection = Range16::caret(marked.end);
        let (a, b) = (byte_offset(&self.text, marked.start), byte_offset(&self.text, marked.end));
        let text = self.text[a..b].to_string();
        events.push(InputKind::Text(if text.is_empty() {
            TextEvent::ComposeCancel
        } else {
            TextEvent::ComposeEnd { text }
        }));
        events
    }

    /// `deleteBackward` (UIKit's `UIKeyInput`): the selection goes, or
    /// else the grapheme before the caret; the core gets `delete` backward
    /// by grapheme, which deletes a selection the same way (09 §6.2).
    /// During a composition the deletion is the composition's: its
    /// selected part, or the grapheme before its caret, goes, and the rest
    /// is the composition with the caret where the deletion was; one left
    /// empty is cancelled. A caret at the composition's start deletes
    /// nothing.
    pub fn delete_backward(&mut self) -> Vec<InputKind> {
        if self.discarding || self.session.is_none() {
            return Vec::new();
        }
        if let Some(marked) = self.marked {
            let composed = self.slice(marked);
            let start = self.selection.start.clamp(marked.start, marked.end) - marked.start;
            let end = self.selection.end.clamp(marked.start, marked.end) - marked.start;
            let (a, b) = (byte_offset(&composed, start), byte_offset(&composed, end));
            let from = if a < b {
                a
            } else {
                match grapheme_boundaries(&composed).filter(|&at| at < a).last() {
                    Some(before) => before,
                    None => return Vec::new(),
                }
            };
            let rest = format!("{}{}", &composed[..from], &composed[b.max(a)..]);
            let caret = Range16::caret(composed[..from].encode_utf16().count());
            return self.set_marked_text(&rest, caret, None);
        }
        let range = if self.selection.is_empty() {
            let caret = byte_offset(&self.text, self.selection.start);
            let before = grapheme_boundaries(&self.text).filter(|&at| at < caret).last();
            let Some(before) = before else { return Vec::new() };
            Range16::new(self.text[..before].encode_utf16().count(), self.selection.start)
        } else {
            self.selection
        };
        let removed = self.splice(range, "");
        self.selection = Range16::caret(removed.start);
        vec![InputKind::Text(TextEvent::Delete {
            direction: DeleteDirection::Backward,
            unit: DeleteUnit::Grapheme,
        })]
    }

    /// `setSelectedTextRange:` (UIKit): the input system moved the
    /// selection, as the keyboard's trackpad does. Inside a composition
    /// the composition's caret moves: `compose` with its text and the new
    /// cursor. Out of it, the composition is committed as it stands first
    /// (`compose-end`), then the core gets `select`.
    pub fn select(&mut self, range: Range16) -> Vec<InputKind> {
        if self.discarding || self.session.is_none() {
            return Vec::new();
        }
        let len = self.len16();
        let range = Range16::new(range.start.min(len), range.end.min(len));
        if range == self.selection {
            return Vec::new();
        }
        let mut events = Vec::new();
        if let Some(marked) = self.marked {
            if marked.start <= range.start && range.end <= marked.end {
                let composed = self.slice(marked);
                self.selection = range;
                events.push(InputKind::Text(TextEvent::Compose {
                    cursor: code_points(&composed, range.end - marked.start),
                    text: composed,
                }));
                return events;
            }
            events = self.unmark_text();
        }
        self.selection = range;
        events.push(InputKind::Text(TextEvent::Select { range: self.code_point_range(range) }));
        events
    }

    /// The document's text in `range`.
    fn slice(&self, range: Range16) -> String {
        let (a, b) = (byte_offset(&self.text, range.start), byte_offset(&self.text, range.end));
        self.text[a..b.max(a)].to_string()
    }

    /// `doCommandBySelector:`: during a press it is the press without
    /// text, which the core's key chain handles (moving the caret,
    /// deleting, Return, Tab, Escape); outside one (a menu, a service) it
    /// is nothing: those commands reach the core as their own inputs.
    /// While a composition runs the command is the composition's; once
    /// the press ended it, the input method passes the press on. The
    /// press's `key` input goes when the press ends.
    pub fn do_command(&mut self) {
        if self.discarding {
            return;
        }
        let composing = self.marked.is_some();
        let Some(press) = self.press.as_mut() else { return };
        press.answered = true;
        if !composing && press.passes_on() {
            press.due = true;
        }
    }

    /// The input method composes or rewrites text with the press in
    /// progress. What it passed on of the press before goes first, so the
    /// inputs keep their order.
    fn compose_with_press(&mut self) -> Vec<InputKind> {
        let Some(press) = self.press.as_mut() else { return Vec::new() };
        press.answered = true;
        press.composed = true;
        press.take_due().map(InputKind::Key).into_iter().collect()
    }

    fn code_point_range(&self, range: Range16) -> TextRange {
        TextRange { start: code_points(&self.text, range.start), end: code_points(&self.text, range.end) }
    }

    fn replace_selection(&mut self, text: &str) {
        let inserted = self.splice(self.selection, text);
        self.selection = Range16::caret(inserted.end);
    }

    /// Replaces `range` (clamped to the document) with `text`; returns
    /// where `text` now is.
    fn splice(&mut self, range: Range16, text: &str) -> Range16 {
        let a = byte_offset(&self.text, range.start);
        let b = byte_offset(&self.text, range.end).max(a);
        let start = self.text[..a].encode_utf16().count();
        self.text.replace_range(a..b, text);
        Range16 { start, end: start + text.encode_utf16().count() }
    }
}

/// Whether a secure session wants the system's secure event input, and
/// the calls that keep it balanced: on while a secure input has focus in
/// the key window, off otherwise (09 §6.1 item 6).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SecureInput {
    on: bool,
}

impl SecureInput {
    /// `Some(true)` to enable, `Some(false)` to disable, `None` for no
    /// change.
    pub fn want(&mut self, on: bool) -> Option<bool> {
        (self.on != on).then(|| {
            self.on = on;
            on
        })
    }

    pub fn is_on(self) -> bool {
        self.on
    }
}

#[cfg(test)]
mod tests {
    use desen_frame::{KeyPhase, Modifiers, TextInputType};

    use super::*;

    fn session(phase: TextInputPhase, value: &str, selection: (u32, u32)) -> TextInputSession {
        TextInputSession {
            target: None,
            phase,
            caret: Rect::new(10.0, 20.0, 1.0, 16.0),
            value: value.into(),
            selection: TextRange { start: selection.0, end: selection.1 },
            preedit: None,
            input_type: TextInputType::Line,
            keyboard_type: "default".into(),
            autocomplete: None,
            secure: false,
            readonly: false,
            editable: true,
            reset: false,
        }
    }

    fn open(value: &str, at: u32) -> TextInputClient {
        let mut c = TextInputClient::new();
        c.apply(&session(TextInputPhase::Open, value, (at, at)));
        c
    }

    fn key(name: &str, text: Option<&str>) -> KeyInput {
        KeyInput {
            kind: KeyPhase::Down,
            key: name.into(),
            physical: name.into(),
            text: text.map(Into::into),
            repeat: false,
            modifiers: Modifiers::default(),
            clipboard: None,
        }
    }

    fn text(event: TextEvent) -> InputKind {
        InputKind::Text(event)
    }

    /// A press as the view runs it: `method` is what the input method
    /// does with it. Returns every input the press made, in order, and
    /// the `key` input whose release goes.
    fn run(
        c: &mut TextInputClient,
        input: KeyInput,
        method: impl FnOnce(&mut TextInputClient) -> Vec<InputKind>,
    ) -> (Vec<InputKind>, Option<KeyInput>) {
        c.begin_press(Some(input));
        let mut inputs = method(c);
        let pressed = c.end_press();
        inputs.extend(pressed.inputs);
        (inputs, pressed.sent)
    }

    #[test]
    fn delete_backward_takes_the_selection_or_one_grapheme() {
        let delete =
            text(TextEvent::Delete { direction: DeleteDirection::Backward, unit: DeleteUnit::Grapheme });
        let mut c = open("ae\u{301}😀", 3);
        assert_eq!(c.delete_backward(), std::slice::from_ref(&delete));
        assert_eq!(c.substring(Range16::new(0, 99)).unwrap().0, "a😀", "e and its accent go together");
        assert_eq!(c.selected_range(), Some(Range16::caret(1)));
        let mut c = open("a😀b", 2);
        assert_eq!(c.delete_backward(), std::slice::from_ref(&delete));
        assert_eq!(
            (c.substring(Range16::new(0, 99)).unwrap().0, c.selected_range()),
            ("ab".into(), Some(Range16::caret(1)))
        );
        let mut c = TextInputClient::new();
        c.apply(&session(TextInputPhase::Open, "hello", (1, 4)));
        assert_eq!(c.delete_backward(), [delete]);
        assert_eq!(c.substring(Range16::new(0, 99)).unwrap().0, "ho");
        let mut at_start = open("x", 0);
        assert_eq!(at_start.delete_backward(), [], "nothing before the caret");
        assert_eq!(TextInputClient::new().delete_backward(), [], "no session");
    }

    #[test]
    fn delete_backward_in_a_composition_shortens_it() {
        let mut c = open("", 0);
        c.set_marked_text("にほ", Range16::caret(2), None);
        assert_eq!(c.delete_backward(), [text(TextEvent::Compose { text: "に".into(), cursor: 1 })]);
        assert_eq!(c.marked_range(), Some(Range16::new(0, 1)));
        assert_eq!(c.delete_backward(), [text(TextEvent::ComposeCancel)]);
        assert_eq!(c.marked_range(), None);
    }

    #[test]
    fn delete_backward_in_a_composition_takes_what_is_before_its_caret() {
        let mut c = open("", 0);
        c.set_marked_text("abc", Range16::caret(1), None);
        assert_eq!(c.delete_backward(), [text(TextEvent::Compose { text: "bc".into(), cursor: 0 })]);
        assert_eq!(
            (c.marked_range(), c.selected_range()),
            (Some(Range16::new(0, 2)), Some(Range16::caret(0)))
        );
        assert_eq!(c.delete_backward(), [], "the caret is at the composition's start");
        let mut c = open("x", 1);
        c.set_marked_text("abcd", Range16::new(1, 3), None);
        assert_eq!(
            c.delete_backward(),
            [text(TextEvent::Compose { text: "ad".into(), cursor: 1 })],
            "the selected part goes"
        );
        assert_eq!(c.substring(Range16::new(0, 99)).unwrap().0, "xad");
    }

    #[test]
    fn the_input_system_moves_the_caret_inside_a_composition() {
        let mut c = open("x", 1);
        c.set_marked_text("にほん", Range16::caret(3), None);
        assert_eq!(
            c.select(Range16::caret(2)),
            [text(TextEvent::Compose { text: "にほん".into(), cursor: 1 })]
        );
        assert_eq!(c.marked_range(), Some(Range16::new(1, 4)), "the composition goes on");
        assert_eq!(
            c.select(Range16::caret(0)),
            [
                text(TextEvent::ComposeEnd { text: "にほん".into() }),
                text(TextEvent::Select { range: TextRange { start: 0, end: 0 } })
            ],
            "leaving it commits it first"
        );
        assert_eq!(c.marked_range(), None);
    }

    #[test]
    fn a_late_result_is_only_for_the_focus_that_asked() {
        let mut c = open("a", 1);
        let ticket = c.ticket().unwrap();
        c.apply(&session(TextInputPhase::Update, "ab", (2, 2)));
        assert!(c.redeems(ticket), "an update is the same focus");
        c.apply(&session(TextInputPhase::Open, "other", (0, 0)));
        assert!(!c.redeems(ticket), "focus moved to another input");
        let mut c = open("a", 1);
        let ticket = c.ticket().unwrap();
        c.apply(&session(TextInputPhase::Close, "", (0, 0)));
        assert!(!c.redeems(ticket) && c.ticket().is_none(), "closed");
        c.apply(&session(TextInputPhase::Open, "a", (1, 1)));
        assert!(!c.redeems(ticket), "reopened is another focus");
        assert!(c.redeems(c.ticket().unwrap()));
    }

    #[test]
    fn a_closed_focus_never_comes_back() {
        let mut c = open("a", 1);
        let ticket = c.ticket().unwrap();
        assert!(c.close().changed && !c.redeems(ticket) && c.ticket().is_none(), "closed");
        c.close();
        assert!(!c.redeems(ticket) && c.ticket().is_none(), "a second close keeps it ended");
        c.apply(&session(TextInputPhase::Open, "a", (1, 1)));
        let reopened = c.ticket().unwrap();
        assert_ne!(reopened, ticket, "a reopened focus is newer, never the closed one again");
        assert!(!c.redeems(ticket) && c.redeems(reopened));
    }

    #[test]
    fn a_press_running_at_the_views_end_comes_to_nothing() {
        let mut c = open("", 0);
        c.begin_press(Some(key("a", Some("a"))));
        c.end();
        let pressed = c.end_press();
        assert!(pressed.inputs.is_empty() && pressed.sent.is_none(), "no key goes");
        assert_eq!(c.len16(), 0, "the ended document is not written");
        let mut c = open("", 0);
        c.begin_press(Some(key("a", Some("a"))));
        c.close();
        assert!(!c.end_press().inputs.is_empty(), "a close from the core keeps the press");
    }

    #[test]
    fn the_input_system_moves_the_selection() {
        let mut c = open("a😀b", 0);
        assert_eq!(
            c.select(Range16::new(1, 3)),
            [text(TextEvent::Select { range: TextRange { start: 1, end: 2 } })]
        );
        assert_eq!(c.select(Range16::new(1, 3)), [], "the same selection is no event");
        assert_eq!(
            c.select(Range16::new(9, 99)),
            [text(TextEvent::Select { range: TextRange { start: 3, end: 3 } })]
        );
        assert_eq!(c.selected_range(), Some(Range16::caret(4)));
    }

    #[test]
    fn offsets_convert_between_code_points_and_utf16() {
        let s = "a😀b";
        assert_eq!(
            (utf16_offset(s, 0), utf16_offset(s, 1), utf16_offset(s, 2), utf16_offset(s, 3)),
            (0, 1, 3, 4)
        );
        assert_eq!(utf16_offset(s, 9), 4, "clamped");
        assert_eq!(
            (code_points(s, 0), code_points(s, 1), code_points(s, 3), code_points(s, 4)),
            (0, 1, 2, 3)
        );
        assert_eq!(code_points(s, 2), 1, "inside a surrogate pair: the pair is not counted");
        assert_eq!(byte_offset(s, 2), 1);
        assert_eq!(byte_offset(s, 3), 5);
    }

    #[test]
    fn a_session_is_the_document_in_utf16_units() {
        let mut c = TextInputClient::new();
        assert_eq!(c.selected_range(), None);
        assert!(!c.uses_input_method());
        let applied = c.apply(&session(TextInputPhase::Open, "😀ab", (1, 3)));
        assert_eq!(applied, Applied { discard: false, context_changed: true, changed: true });
        assert_eq!(c.selected_range(), Some(Range16::new(2, 4)));
        assert_eq!(c.marked_range(), None);
        assert_eq!(c.substring(Range16::new(0, 3)), Some(("😀a".into(), Range16::new(0, 3))));
        assert_eq!(
            c.substring(Range16::new(1, 9)),
            Some(("😀ab".into(), Range16::new(0, 4))),
            "clamped, and widened to whole code points"
        );
        assert_eq!(c.caret(), Some(Rect::new(10.0, 20.0, 1.0, 16.0)));
        // The same session again changes nothing.
        let again = c.apply(&session(TextInputPhase::Update, "😀ab", (1, 3)));
        assert_eq!(again, Applied::default());
        // Readonly and secure inputs take no input method.
        let mut readonly = session(TextInputPhase::Update, "x", (0, 0));
        readonly.readonly = true;
        assert!(c.apply(&readonly).context_changed);
        assert!(!c.uses_input_method());
        let mut secure = session(TextInputPhase::Update, "x", (0, 0));
        secure.secure = true;
        c.apply(&secure);
        assert!(c.secure() && !c.uses_input_method());
        assert_eq!(c.substring(Range16::new(0, 1)), None, "a secure input shows nothing");
        let closed = c.apply(&session(TextInputPhase::Close, "", (0, 0)));
        assert_eq!(closed, Applied { discard: false, context_changed: false, changed: true });
        assert_eq!(c.session(), None);
    }

    #[test]
    fn a_typed_press_is_its_key_input_with_the_text() {
        let mut c = open("ab", 2);
        c.begin_press(Some(key("c", Some("c"))));
        // The input goes when the press ends; the document follows at once.
        assert!(c.insert_text("c", None).is_empty());
        assert_eq!(c.substring(Range16::new(0, 9)).unwrap().0, "abc");
        assert_eq!(c.selected_range(), Some(Range16::caret(3)));
        let pressed = c.end_press();
        let typed = key("c", Some("c"));
        assert_eq!(pressed, Pressed { inputs: vec![InputKind::Key(typed.clone())], sent: Some(typed) });
        // The input method may type something else than the key alone.
        let (inputs, _) = run(&mut c, key("a", Some("a")), |c| c.insert_text("α", None));
        assert_eq!(inputs, [InputKind::Key(key("a", Some("α")))]);
    }

    #[test]
    fn a_press_that_types_twice_is_one_key_input_with_both_texts() {
        let mut c = open("ab", 2);
        let (inputs, sent) = run(&mut c, key("a", Some("a")), |c| {
            let mut inputs = c.insert_text("α", None);
            inputs.extend(c.insert_text("β", None));
            inputs
        });
        // Never a key input with text and an insert for one press (09
        // §6.3 item 1).
        assert_eq!(inputs, [InputKind::Key(key("a", Some("αβ")))]);
        assert_eq!(sent, Some(key("a", Some("αβ"))), "its release goes too");
        assert_eq!(c.substring(Range16::new(0, 9)).unwrap().0, "abαβ");
        assert_eq!(c.selected_range(), Some(Range16::caret(4)));
        // Text and a command in one press: one input, with the text.
        let (inputs, _) = run(&mut c, key("Space", Some(" ")), |c| {
            let inputs = c.insert_text(" ", None);
            c.do_command();
            inputs
        });
        assert_eq!(inputs, [InputKind::Key(key("Space", Some(" ")))]);
        // Text typed before a composition the press starts goes first.
        let (inputs, sent) = run(&mut c, key("n", Some("n")), |c| {
            let mut inputs = c.insert_text("n", None);
            inputs.extend(c.set_marked_text("ㄴ", Range16::caret(1), None));
            inputs
        });
        let compose = text(TextEvent::Compose { text: "ㄴ".into(), cursor: 1 });
        assert_eq!(inputs, [InputKind::Key(key("n", Some("n"))), compose]);
        assert_eq!(sent, Some(key("n", Some("n"))));
    }

    #[test]
    fn a_command_is_the_key_input_without_text() {
        let mut c = open("ab", 1);
        let (inputs, sent) = run(&mut c, key("Backspace", None), |c| {
            c.do_command();
            c.do_command();
            Vec::new()
        });
        assert_eq!(inputs, [InputKind::Key(key("Backspace", None))], "one press, one input");
        assert_eq!(sent, Some(key("Backspace", None)));
        // Space types through insertText; Return is a command.
        let (inputs, _) = run(&mut c, key("Enter", None), |c| {
            c.do_command();
            Vec::new()
        });
        assert_eq!(inputs, [InputKind::Key(key("Enter", None))]);
        // A command with no press (a menu, a service) sends nothing.
        c.do_command();
        assert_eq!(c.end_press(), Pressed::default());
        // Control characters are no text: the key goes without.
        let (inputs, _) = run(&mut c, key("Enter", None), |c| c.insert_text("\r", None));
        assert_eq!(inputs, [InputKind::Key(key("Enter", None))]);
        assert_eq!(c.substring(Range16::new(0, 9)).unwrap().0, "ab", "nothing was typed");
    }

    #[test]
    fn a_composition_keeps_its_presses() {
        let mut c = open("ab", 1);
        // A dead key: the accent is composed, the press never sent.
        c.begin_press(Some(key("e", None)));
        let composed = c.set_marked_text("´", Range16::caret(1), None);
        assert_eq!(composed, [text(TextEvent::Compose { text: "´".into(), cursor: 1 })]);
        assert_eq!(c.end_press(), Pressed::default());
        assert_eq!(c.marked_range(), Some(Range16::new(1, 2)));
        assert_eq!(c.substring(Range16::new(0, 9)).unwrap().0, "a´b");
        // The letter commits: compose-end, and that press is not sent
        // either (09 §6.3 item 2).
        c.begin_press(Some(key("e", Some("e"))));
        assert_eq!(c.insert_text("é", None), [text(TextEvent::ComposeEnd { text: "é".into() })]);
        assert_eq!(c.end_press(), Pressed::default());
        assert_eq!(c.marked_range(), None);
        assert_eq!(c.substring(Range16::new(0, 9)).unwrap().0, "aéb");
        assert_eq!(c.selected_range(), Some(Range16::caret(2)));
        // Return during a composition belongs to it: only compose-end.
        c.begin_press(Some(key("k", Some("k"))));
        c.set_marked_text("か", Range16::caret(1), None);
        c.end_press();
        c.begin_press(Some(key("Enter", None)));
        c.do_command();
        assert_eq!(c.insert_text("書", None), [text(TextEvent::ComposeEnd { text: "書".into() })]);
        assert_eq!(c.end_press(), Pressed::default(), "the input method has the press");
    }

    #[test]
    fn a_press_that_ends_a_composition_and_is_passed_on_goes() {
        let composing = |marked: &str| {
            let mut c = open("", 0);
            c.set_marked_text(marked, Range16::caret(1), None);
            c
        };
        let end = |marked: &str| text(TextEvent::ComposeEnd { text: marked.into() });
        // A Korean input method commits the syllable, then passes the
        // caret key on as a command: the caret moves (09 §6.3 item 2 drops
        // only what the composition consumed).
        let mut c = composing("한");
        let (inputs, sent) = run(&mut c, key("ArrowLeft", None), |c| {
            let inputs = c.insert_text("한", None);
            c.do_command();
            inputs
        });
        assert_eq!(inputs, [end("한"), InputKind::Key(key("ArrowLeft", None))]);
        assert_eq!(sent, Some(key("ArrowLeft", None)), "its release goes too");
        // Tab moves the focus on.
        let mut c = composing("한");
        let (inputs, _) = run(&mut c, key("Tab", None), |c| {
            let inputs = c.insert_text("한", None);
            c.do_command();
            inputs
        });
        assert_eq!(inputs, [end("한"), InputKind::Key(key("Tab", None))]);
        // Space commits and types its space: the press's key with it.
        let mut c = composing("한");
        let (inputs, _) = run(&mut c, key("Space", Some(" ")), |c| {
            let mut inputs = c.insert_text("한", None);
            inputs.extend(c.insert_text(" ", None));
            inputs
        });
        assert_eq!(inputs, [end("한"), InputKind::Key(key("Space", Some(" ")))]);
        assert_eq!(c.substring(Range16::new(0, 9)).unwrap().0, "한 ");
        // Enter is the composition's: only compose-end (item 3), whether
        // the input method passes it on as a command or as a line break.
        let mut c = composing("한");
        let (inputs, sent) = run(&mut c, key("Enter", None), |c| {
            let mut inputs = c.insert_text("한", None);
            c.do_command();
            inputs.extend(c.insert_text("\n", None));
            inputs
        });
        assert_eq!((inputs, sent), (vec![end("한")], None));
        assert_eq!(c.substring(Range16::new(0, 9)).unwrap().0, "한");
        // A command while the composition still runs is the composition's.
        let mut c = composing("か");
        let (inputs, sent) = run(&mut c, key("ArrowLeft", None), |c| {
            c.do_command();
            Vec::new()
        });
        assert_eq!((inputs, sent), (Vec::new(), None));
    }

    #[test]
    fn marked_text_follows_the_input_method() {
        let mut c = open("xy", 1);
        // Typing kana: the marked range grows, the caret at the given end.
        c.set_marked_text("k", Range16::caret(1), None);
        let events = c.set_marked_text("か😀", Range16::new(1, 3), None);
        assert_eq!(events, [text(TextEvent::Compose { text: "か😀".into(), cursor: 2 })]);
        assert_eq!(c.marked_range(), Some(Range16::new(1, 4)));
        assert_eq!(c.selected_range(), Some(Range16::new(2, 4)));
        // Deleting it all cancels.
        assert_eq!(c.set_marked_text("", Range16::caret(0), None), [text(TextEvent::ComposeCancel)]);
        assert_eq!(c.marked_range(), None);
        assert_eq!(c.substring(Range16::new(0, 9)).unwrap().0, "xy");
        assert!(c.set_marked_text("", Range16::caret(0), None).is_empty(), "nothing to cancel");
        // unmarkText commits what is marked.
        c.set_marked_text("に", Range16::caret(1), None);
        assert_eq!(c.unmark_text(), [text(TextEvent::ComposeEnd { text: "に".into() })]);
        assert!(c.unmark_text().is_empty());
        assert_eq!(c.substring(Range16::new(0, 9)).unwrap().0, "xにy");
    }

    #[test]
    fn replacements_outside_a_composition() {
        let mut c = open("abc", 1);
        // The character viewer inserts at the selection.
        assert_eq!(c.insert_text("😀", None), [text(TextEvent::Insert { text: "😀".into() })]);
        assert_eq!(
            c.insert_text("x", Some(Range16::caret(3))),
            [text(TextEvent::Insert { text: "x".into() })]
        );
        // Dictation or autocorrect replaces another range, in code points.
        let events = c.insert_text("Z", Some(Range16::new(0, 3)));
        assert_eq!(
            events,
            [text(TextEvent::Replace { range: TextRange { start: 0, end: 2 }, text: "Z".into() })]
        );
        assert_eq!(c.substring(Range16::new(0, 9)).unwrap().0, "Zxbc");
        // Reconversion composes over other text: selected first.
        let events = c.set_marked_text("び", Range16::caret(1), Some(Range16::new(2, 3)));
        assert_eq!(
            events,
            [
                text(TextEvent::Select { range: TextRange { start: 2, end: 3 } }),
                text(TextEvent::Compose { text: "び".into(), cursor: 1 }),
            ]
        );
        assert_eq!(c.substring(Range16::new(0, 9)).unwrap().0, "Zxびc");
        // A press whose text replaces a range is the input method's.
        let mut c = open("aa", 2);
        c.begin_press(Some(key("a", Some("a"))));
        let events = c.insert_text("â", Some(Range16::new(1, 2)));
        assert_eq!(
            events,
            [text(TextEvent::Replace { range: TextRange { start: 1, end: 2 }, text: "â".into() })]
        );
        assert_eq!(c.end_press(), Pressed::default());
    }

    #[test]
    fn a_press_nobody_answered_goes_as_it_is() {
        let mut c = open("", 0);
        c.begin_press(Some(key("h", Some("h"))));
        let pressed = c.end_press();
        assert_eq!(pressed.inputs, [InputKind::Key(key("h", Some("h")))]);
        assert_eq!(pressed.sent, Some(key("h", Some("h"))));
        assert_eq!(c.substring(Range16::new(0, 9)).unwrap().0, "h");
        // A key never sent stays unsent.
        c.begin_press(None);
        assert_eq!(c.end_press(), Pressed::default());
        assert_eq!(c.end_press(), Pressed::default(), "no press");
    }

    #[test]
    fn the_core_decides_the_composition() {
        let mut c = open("ab", 1);
        c.set_marked_text("か", Range16::caret(1), None);
        // The core's session shows the same composition: nothing to drop.
        let mut composing = session(TextInputPhase::Update, "aかb", (2, 2));
        composing.preedit = Some(TextRange { start: 1, end: 2 });
        assert!(!c.apply(&composing).discard);
        assert_eq!(c.marked_range(), Some(Range16::new(1, 2)));
        // The core ended it itself (a clipboard command commits a preedit)
        // without a reset: the input method's composition is over too.
        let ended = session(TextInputPhase::Update, "aかb", (2, 2));
        assert!(c.apply(&ended).discard);
        assert_eq!(c.marked_range(), None);
        assert!(!c.apply(&ended).discard, "once");
        // A reset drops it as well (09 §6.1 item 5).
        c.set_marked_text("x", Range16::caret(1), None);
        let mut reset = session(TextInputPhase::Update, "new", (3, 3));
        reset.reset = true;
        let applied = c.apply(&reset);
        assert!(applied.discard && applied.changed);
        assert_eq!(c.substring(Range16::new(0, 9)).unwrap().0, "new");
        // Closing during a composition drops it.
        c.set_marked_text("y", Range16::caret(1), None);
        let closed = c.apply(&session(TextInputPhase::Close, "", (0, 0)));
        assert_eq!(closed, Applied { discard: true, context_changed: true, changed: true });
    }

    #[test]
    fn what_the_input_method_does_while_it_discards_is_not_heard() {
        let mut c = open("ab", 1);
        c.set_marked_text("か", Range16::caret(1), None);
        let mut reset = session(TextInputPhase::Update, "ab", (1, 1));
        reset.reset = true;
        assert!(c.apply(&reset).discard);
        // An input method may answer discardMarkedText by committing what
        // it had: the core ended that composition already.
        c.set_discarding(true);
        assert!(c.insert_text("か", None).is_empty());
        assert!(c.set_marked_text("か", Range16::caret(1), None).is_empty());
        assert!(c.unmark_text().is_empty());
        c.do_command();
        c.set_discarding(false);
        assert_eq!(c.substring(Range16::new(0, 9)).unwrap().0, "ab");
        assert_eq!(c.marked_range(), None);
        // Afterwards the input method is heard again.
        assert_eq!(c.insert_text("x", None), [text(TextEvent::Insert { text: "x".into() })]);
    }

    #[test]
    fn secure_input_stays_balanced() {
        let mut secure = SecureInput::default();
        assert_eq!(secure.want(false), None);
        assert_eq!(secure.want(true), Some(true));
        assert_eq!(secure.want(true), None);
        assert!(secure.is_on());
        assert_eq!(secure.want(false), Some(false));
        assert_eq!(secure.want(false), None);
    }
}
