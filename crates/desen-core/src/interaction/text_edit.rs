//! The text input model (schema/03 C17, I1–I10) and the text-input session
//! data (09 §6.1).
//!
//! `TextInput` owns one input's value, selection, composition and undo
//! stack. Offsets are UTF-8 byte offsets into the value, always on
//! grapheme boundaries; `input.selection` counts graphemes and the
//! text-input protocol counts code points, and both have conversions.
//! Every operation returns an `EditOutcome` saying what the runtime must
//! write, dispatch or request.
//!
//! The pipeline (I5) applies newlines, case, mask, max-length and NFC.
//! External design writes bypass formatting (I6).

use desen_frame::{
    ClipboardCommand, DeleteDirection, DeleteUnit, KeyInput, KeyPhase, Os, Point, Rect, TextEvent,
    TextInputPhase, TextInputSession, TextInputType, TextRange,
};

use super::constants::{HISTORY_STEPS, TYPING_MERGE_MS, effective_caret_blink};
use super::keys::{HistoryCommand, history_command, is_select_all};
use super::{
    CharData, Segmenter, ceil_grapheme, floor_grapheme, grapheme_count, grapheme_offset, is_apple,
    next_grapheme, next_word_boundary, prev_grapheme, prev_word_boundary,
};

/// Text geometry of the input's laid-out display text, in the input's
/// local px. The runtime implements it over the paragraph layout.
/// Offsets are byte offsets into the display text; results are sanitized.
pub trait TextLayoutQuery {
    /// The caret box for a caret at `offset`.
    fn caret_rect(&self, offset: usize) -> Rect;
    /// The number of visual (wrapped) lines, at least 1.
    fn line_count(&self) -> usize;
    /// The visual line holding a caret at `offset`; a wrap position
    /// belongs to the line it starts.
    fn line_of(&self, offset: usize) -> usize;
    /// The caret offsets of a visual line's start and end. The end stops
    /// before a hard break's newline and before the spaces a soft wrap
    /// hangs, so the caret stays on the line.
    fn line_bounds(&self, line: usize) -> (usize, usize);
    /// The caret offset on `line` nearest to `x`.
    fn offset_on_line(&self, line: usize, x: f32) -> usize;
    /// The caret offset nearest to a point.
    fn offset_at_point(&self, point: Point) -> usize;
    /// The content box height, for PageUp and PageDown.
    fn viewport_height(&self) -> f32;
}

/// `input.type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InputKind {
    Line,
    Multiline,
}

/// `input.formatting.case`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Case {
    Upper,
    Lower,
}

/// The rows that shape an input's behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InputConfig {
    pub kind: InputKind,
    /// `input.editable`.
    pub editable: bool,
    /// `input.readonly`, or the effective `manipulation.editable` is false
    /// (I2).
    pub readonly: bool,
    /// `input.secure-entry`.
    pub secure: bool,
    pub case: Option<Case>,
    /// `input.formatting.max-length` in graphemes.
    pub max_length: Option<u32>,
    /// The input's own undo is on: `input.value` does not resolve to a
    /// state listed in a `state.history` (I7).
    pub own_undo: bool,
    /// The paragraph direction (the effective `layout.direction`) is `rtl`.
    pub rtl: bool,
    /// `responsive.platform.os`: picks the I3 key column.
    pub os: Os,
}

/// Why an editing session ended in a commit (I4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommitCause {
    Enter,
    Leave,
}

/// An `input.commit` to dispatch: after the key's built-ins for Enter, in
/// the transaction that ended the session for a leave (06 §9.3).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Commit {
    pub value: String,
    pub cause: CommitCause,
    pub changed: bool,
}

/// What an operation did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EditOutcome {
    /// The input used the key or event (06 §9.5).
    pub consumed: bool,
    /// The value changed: write `input.value` in this task.
    pub value_changed: bool,
    /// The selection, caret or composition changed: update readouts,
    /// reveal the caret (I9) and send a session `update`.
    pub selection_changed: bool,
    pub commit: Option<Commit>,
    /// Text for the clipboard (a `clipboard-write` request).
    pub copy: Option<String>,
}

impl EditOutcome {
    fn used() -> Self {
        EditOutcome { consumed: true, ..EditOutcome::default() }
    }
}

/// The session fields that come from rows the model does not interpret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionFields<'a> {
    /// `input.keyboard-type`.
    pub keyboard_type: &'a str,
    /// `input.autocomplete`.
    pub autocomplete: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Composition {
    /// The selection the composed text replaces.
    start: usize,
    end: usize,
    text: String,
    /// The IME cursor, a byte offset into `text`.
    cursor: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct State {
    value: String,
    anchor: usize,
    focus: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Step {
    before: State,
    after: State,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Grapheme,
    Word,
    Paragraph,
    Document,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Motion {
    Grapheme(bool),
    Word(bool),
    LineEdge(bool),
    Line(bool),
    Document(bool),
    Page(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Removal {
    Grapheme(bool),
    Word(bool),
    /// To the visual line's start (backward) or end (forward).
    Line(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Action {
    Move(Motion, bool),
    Delete(Removal),
    SelectAll,
    Undo,
    Redo,
    Enter,
    Insert(String),
}

/// How an insertion joins the undo history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InsertSource {
    /// Typing, text events and composition ends: merges within
    /// TYPING_MERGE.
    Typing,
    /// Paste and drop: a step of its own.
    Paste,
}

/// One text input's editing state.
#[derive(Debug, Clone, PartialEq)]
pub struct TextInput {
    config: InputConfig,
    value: String,
    mask: Option<super::text_mask::Mask>,
    anchor: usize,
    focus: usize,
    composition: Option<Composition>,
    goal_x: Option<f32>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// The time of the last typing edit while typing still merges.
    merge_from: Option<f64>,
    focused: bool,
    focused_before: bool,
    /// The value when the editing session began.
    session_value: String,
    /// The next session message tells the shell to reset its IME: the
    /// value was written from outside, or the core ended a composition.
    reset_pending: bool,
    blink_start: f64,
    drag: Option<(usize, usize, Unit)>,
}

fn code_points(text: &str, offset: usize) -> u32 {
    let offset = super::floor_char_boundary(text, offset);
    u32::try_from(text[..offset].chars().count()).unwrap_or(u32::MAX)
}

fn from_code_points(text: &str, count: u32) -> usize {
    text.char_indices().nth(count as usize).map_or(text.len(), |(i, _)| i)
}

impl TextInput {
    /// A mounted input holding `value` (already NFC), caret at 0.
    pub fn new(value: &str, config: InputConfig) -> Self {
        TextInput {
            config,
            value: value.to_string(),
            mask: None,
            anchor: 0,
            focus: 0,
            composition: None,
            goal_x: None,
            undo: Vec::new(),
            redo: Vec::new(),
            merge_from: None,
            focused: false,
            focused_before: false,
            session_value: value.to_string(),
            reset_pending: false,
            blink_start: 0.0,
            drag: None,
        }
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn config(&self) -> &InputConfig {
        &self.config
    }

    /// The selection as (anchor, focus) byte offsets.
    pub fn selection(&self) -> (usize, usize) {
        (self.anchor, self.focus)
    }

    /// The selection as an ordered byte range.
    pub fn selection_range(&self) -> (usize, usize) {
        (self.anchor.min(self.focus), self.anchor.max(self.focus))
    }

    /// Copyable selected bytes, owned by this input's native selection model.
    /// The caller may read without mutating caret, undo, composition or value.
    pub fn selected_text(&self) -> Option<&str> {
        let (start, end) = self.selection_range();
        (self.focused
            && self.config.editable
            && !self.config.secure
            && self.composition.is_none()
            && start != end)
            .then(|| &self.value[start..end])
    }

    /// The `input.selection` readout: grapheme indices, `start <= end`.
    pub fn selection_graphemes(&self, seg: &impl Segmenter) -> TextRange {
        let (start, end) = self.selection_range();
        let count =
            |offset: usize| u32::try_from(grapheme_count(seg, &self.value[..offset])).unwrap_or(u32::MAX);
        TextRange { start: count(start), end: count(end) }
    }

    /// The `input.caret.position` readout: the focus end's grapheme index.
    pub fn caret_position(&self, seg: &impl Segmenter) -> u32 {
        u32::try_from(grapheme_count(seg, &self.value[..self.focus])).unwrap_or(u32::MAX)
    }

    /// Whether the input is in an editing session: focused, editable and
    /// not readonly (`content.text.editing`, I2, I4).
    pub fn editing(&self) -> bool {
        self.focused && self.config.editable && !self.config.readonly
    }

    /// The composed (preedit) text, if a composition runs.
    pub fn preedit(&self) -> Option<&str> {
        self.composition.as_ref().map(|c| c.text.as_str())
    }

    /// The text to lay out and paint: the value with the preedit in place
    /// of the selection it replaces, and the preedit's byte range in it
    /// (painted underlined, I3).
    pub fn display(&self, out: &mut String) -> Option<(usize, usize)> {
        out.clear();
        match &self.composition {
            None => {
                out.push_str(&self.value);
                None
            }
            Some(c) => {
                let start = super::floor_char_boundary(&self.value, c.start);
                let end = super::floor_char_boundary(&self.value, c.end).max(start);
                out.push_str(&self.value[..start]);
                out.push_str(&c.text);
                out.push_str(&self.value[end..]);
                Some((start, start + c.text.len()))
            }
        }
    }

    /// The caret's byte offset in the display text.
    pub fn display_caret(&self) -> usize {
        match &self.composition {
            None => self.focus,
            Some(c) => c.start + c.cursor,
        }
    }

    fn state(&self) -> State {
        State { value: self.value.clone(), anchor: self.anchor, focus: self.focus }
    }

    fn restore(&mut self, state: State) {
        self.value = state.value;
        self.anchor = super::floor_char_boundary(&self.value, state.anchor);
        self.focus = super::floor_char_boundary(&self.value, state.focus);
        self.drag = None;
        self.goal_x = None;
    }

    fn touch_caret(&mut self, t: f64) {
        self.blink_start = t;
    }

    /// Adopt only the rule. Existing values and active preedit are not formatted.
    pub(crate) fn set_mask(&mut self, mask: Option<&str>) {
        if self.mask.as_ref().map(super::text_mask::Mask::source) != mask {
            self.mask = mask.and_then(super::text_mask::Mask::parse);
        }
    }

    fn active_mask(&self) -> Option<&super::text_mask::Mask> {
        (self.config.kind == InputKind::Line).then_some(self.mask.as_ref()).flatten()
    }

    fn masked_edit(
        &self,
        start: usize,
        end: usize,
        inserted: &str,
        seg: &impl Segmenter,
    ) -> Option<(String, usize)> {
        let mask = self.active_mask()?;
        let mut joined = String::with_capacity(self.value.len() - (end - start) + inserted.len());
        joined.push_str(&self.value[..start]);
        joined.push_str(inserted);
        let caret = joined.len();
        joined.push_str(&self.value[end..]);
        let (mut value, from, mut caret) = mask.format(&joined, start, caret, seg);
        if let Some(max) = self.config.max_length {
            let kept = grapheme_count(seg, &value[..from]) + grapheme_count(seg, &value[caret..]);
            let allowed = (max as usize).saturating_sub(kept);
            let end = from + grapheme_offset(seg, &value[from..caret], allowed);
            value.replace_range(end..caret, "");
            caret = end;
        }
        Some((value, caret))
    }

    fn adopt_edit(
        &mut self,
        before: State,
        value: String,
        caret: usize,
        t: f64,
        typing: bool,
        seg: &impl Segmenter,
    ) -> EditOutcome {
        let caret = floor_grapheme(seg, &value, caret);
        let value_changed = before.value != value;
        let selection_changed = before.anchor != caret || before.focus != caret;
        self.value = value;
        self.anchor = caret;
        self.focus = caret;
        if value_changed {
            self.record(before, t, typing);
        }
        self.touch_caret(t);
        EditOutcome { value_changed, selection_changed, ..EditOutcome::default() }
    }

    /// Focus arrived. The first focus that is not a pointer press puts the
    /// caret at the end (`input.selection` unset, schema/03 row); later
    /// focuses keep the last selection.
    pub fn focus_gained(&mut self, t: f64, by_pointer: bool) -> EditOutcome {
        self.focused = true;
        self.merge_from = None;
        self.session_value = self.value.clone();
        self.touch_caret(t);
        let mut outcome = EditOutcome::default();
        if !self.focused_before && !by_pointer {
            self.anchor = self.value.len();
            self.focus = self.value.len();
            outcome.selection_changed = true;
        }
        self.focused_before = true;
        outcome
    }

    /// Focus left. A running composition enters the value through the
    /// pipeline first, then a leave commit ends the session (I4, 06 §9.3
    /// item 7).
    pub fn focus_lost(&mut self, t: f64, u: &(impl Segmenter + CharData)) -> EditOutcome {
        let mut outcome = self.finish_composition(t, u);
        if self.editing() {
            outcome.commit = Some(self.commit(CommitCause::Leave));
        }
        self.focused = false;
        self.merge_from = None;
        self.drag = None;
        self.goal_x = None;
        outcome
    }

    /// New rows. A session that stops editing (readonly, not editable)
    /// commits with `leave`; one that starts takes the current value as
    /// its start.
    pub fn set_config(
        &mut self,
        config: InputConfig,
        t: f64,
        u: &(impl Segmenter + CharData),
    ) -> EditOutcome {
        let was = self.editing();
        let mut outcome = EditOutcome::default();
        if was && (config.readonly || !config.editable) {
            outcome = self.finish_composition(t, u);
            outcome.commit = Some(self.commit(CommitCause::Leave));
        }
        self.config = config;
        if !config.editable || config.secure || !config.own_undo {
            self.undo.clear();
            self.redo.clear();
        }
        if !was && self.editing() {
            self.session_value = self.value.clone();
        }
        outcome
    }

    fn commit(&mut self, cause: CommitCause) -> Commit {
        let changed = self.value != self.session_value;
        self.session_value = self.value.clone();
        Commit { value: self.value.clone(), cause, changed }
    }

    /// The value changed outside the input's own edits (I6): no
    /// formatting, the composition drops and the shell resets its IME,
    /// the undo stacks clear, and the selection goes to the end unless
    /// `input.selection` has an expression (`selection_controlled`; the
    /// runtime then applies it with `set_selection_graphemes`).
    pub fn set_value_external(
        &mut self,
        value: &str,
        selection_controlled: bool,
        t: f64,
        seg: &impl Segmenter,
    ) -> EditOutcome {
        if value == self.value {
            return EditOutcome::default();
        }
        self.value = value.to_string();
        self.composition = None;
        self.reset_pending = true;
        self.undo.clear();
        self.redo.clear();
        self.merge_from = None;
        self.goal_x = None;
        self.drag = None;
        if selection_controlled {
            self.anchor = floor_grapheme(seg, &self.value, self.anchor);
            self.focus = floor_grapheme(seg, &self.value, self.focus);
        } else {
            self.anchor = self.value.len();
            self.focus = self.value.len();
        }
        self.touch_caret(t);
        EditOutcome { value_changed: true, selection_changed: true, ..EditOutcome::default() }
    }

    /// Applies an `input.selection` value in graphemes, clamped with
    /// `start <= end` (the row's bind edge).
    pub fn set_selection_graphemes(&mut self, seg: &impl Segmenter, range: TextRange) -> EditOutcome {
        let (start, end) = (range.start.min(range.end), range.start.max(range.end));
        let anchor = grapheme_offset(seg, &self.value, start as usize);
        let focus = grapheme_offset(seg, &self.value, end as usize);
        self.set_selection(anchor, focus)
    }

    fn set_selection(&mut self, anchor: usize, focus: usize) -> EditOutcome {
        if (anchor, focus) == (self.anchor, self.focus) {
            return EditOutcome::default();
        }
        self.anchor = anchor;
        self.focus = focus;
        EditOutcome { selection_changed: true, ..EditOutcome::default() }
    }

    /// A key press or auto-repeat offered to text editing, step 1 of the
    /// key chain (06 §6.6, I3). Releases are never editing keys.
    pub fn key(
        &mut self,
        input: &KeyInput,
        t: f64,
        u: &(impl Segmenter + CharData),
        layout: &impl TextLayoutQuery,
    ) -> EditOutcome {
        if input.kind != KeyPhase::Down || !self.focused || !self.config.editable {
            return EditOutcome::default();
        }
        if self.composition.is_some() {
            let mut outcome = self.finish_composition(t, u);
            if input.key == "Enter" {
                outcome.consumed = true;
                return outcome;
            }
            let next = self.key(input, t, u, layout);
            return merge(outcome, next);
        }
        let Some(action) = self.action(input) else { return EditOutcome::default() };
        let editing = self.editing();
        match action {
            Action::Move(motion, extend) => self.apply_motion(motion, extend, t, u, layout),
            Action::SelectAll => {
                let mut outcome = self.select_all(t);
                outcome.consumed = true;
                outcome
            }
            Action::Delete(removal) if editing => self.delete(removal, t, u, layout),
            Action::Undo if editing && self.own_undo() => self.undo(t),
            Action::Redo if editing && self.own_undo() => self.redo(t),
            Action::Enter if editing => match self.config.kind {
                InputKind::Line => {
                    self.merge_from = None;
                    EditOutcome { commit: Some(self.commit(CommitCause::Enter)), ..EditOutcome::used() }
                }
                InputKind::Multiline => {
                    let mut outcome = self.insert_text("\n", InsertSource::Typing, t, u);
                    outcome.consumed = true;
                    outcome
                }
            },
            Action::Insert(text) if editing => {
                let mut outcome = self.insert_text(&text, InsertSource::Typing, t, u);
                outcome.consumed = true;
                outcome
            }
            _ => EditOutcome::default(),
        }
    }

    fn own_undo(&self) -> bool {
        self.config.own_undo && !self.config.secure
    }

    /// The I3 binding of a key press on this platform family.
    fn action(&self, input: &KeyInput) -> Option<Action> {
        let apple = is_apple(self.config.os);
        let m = input.modifiers;
        let shift = m.shift;
        let none = !m.ctrl && !m.alt && !m.cmd;
        let only_alt = m.alt && !m.ctrl && !m.cmd;
        let only_cmd = m.cmd && !m.ctrl && !m.alt;
        let only_ctrl = m.ctrl && !m.alt && !m.cmd;
        let word = if apple { only_alt } else { only_ctrl };
        let document = if apple { only_cmd } else { only_ctrl };
        let multiline = self.config.kind == InputKind::Multiline;
        let key = input.key.as_str();
        let action = match key {
            "ArrowLeft" | "ArrowRight" => {
                let forward = (key == "ArrowRight") != self.config.rtl;
                if none {
                    Action::Move(Motion::Grapheme(forward), shift)
                } else if word {
                    Action::Move(Motion::Word(forward), shift)
                } else if apple && only_cmd {
                    Action::Move(Motion::LineEdge(forward), shift)
                } else {
                    return None;
                }
            }
            "ArrowUp" | "ArrowDown" => {
                let down = key == "ArrowDown";
                if apple && only_cmd {
                    Action::Move(Motion::Document(down), shift)
                } else if none && multiline {
                    Action::Move(Motion::Line(down), shift)
                } else {
                    return None;
                }
            }
            "Home" | "End" => {
                let end = key == "End";
                if none {
                    Action::Move(Motion::LineEdge(end), shift)
                } else if document {
                    Action::Move(Motion::Document(end), shift)
                } else {
                    return None;
                }
            }
            "PageUp" | "PageDown" if none && multiline => {
                Action::Move(Motion::Page(key == "PageDown"), shift)
            }
            "Backspace" | "Delete" => {
                let forward = key == "Delete";
                if none {
                    Action::Delete(Removal::Grapheme(forward))
                } else if word {
                    Action::Delete(Removal::Word(forward))
                } else if apple && only_cmd && !forward {
                    Action::Delete(Removal::Line(false))
                } else {
                    return None;
                }
            }
            "Enter" if none => Action::Enter,
            "Enter" | "Tab" | "Escape" => return None,
            _ if is_select_all(input, self.config.os) => Action::SelectAll,
            _ => match history_command(input, self.config.os) {
                Some(HistoryCommand::Undo) => Action::Undo,
                Some(HistoryCommand::Redo) => Action::Redo,
                None if !apple
                    && only_ctrl
                    && !shift
                    && (key == "y" || (!key.is_ascii() && input.physical == "y")) =>
                {
                    Action::Redo
                }
                None => {
                    let text = input.text.as_deref().filter(|text| !text.is_empty())?;
                    if m.ctrl || m.cmd || text.chars().any(char::is_control) {
                        return None;
                    }
                    Action::Insert(text.to_string())
                }
            },
        };
        Some(action)
    }

    fn apply_motion(
        &mut self,
        motion: Motion,
        extend: bool,
        t: f64,
        seg: &impl Segmenter,
        layout: &impl TextLayoutQuery,
    ) -> EditOutcome {
        let (start, end) = self.selection_range();
        let target = match motion {
            Motion::Grapheme(forward) if !extend && start != end => {
                if forward {
                    end
                } else {
                    start
                }
            }
            _ => self.motion_target(motion, seg, layout),
        };
        if !matches!(motion, Motion::Line(_) | Motion::Page(_)) {
            self.goal_x = None;
        }
        self.merge_from = None;
        self.touch_caret(t);
        let anchor = if extend { self.anchor } else { target };
        let mut outcome = self.set_selection(anchor, target);
        outcome.consumed = true;
        outcome
    }

    fn motion_target(
        &mut self,
        motion: Motion,
        seg: &impl Segmenter,
        layout: &impl TextLayoutQuery,
    ) -> usize {
        let text = self.value.as_str();
        let at = self.focus;
        match motion {
            Motion::Grapheme(true) => next_grapheme(seg, text, at),
            Motion::Grapheme(false) => prev_grapheme(seg, text, at),
            Motion::Word(false) => prev_word_start(seg, text, at),
            Motion::Word(true) => self.next_word(seg, at),
            Motion::LineEdge(end) => {
                let (s, e) = layout.line_bounds(layout.line_of(at));
                self.snap(seg, if end { e } else { s })
            }
            Motion::Document(end) => {
                if end {
                    text.len()
                } else {
                    0
                }
            }
            Motion::Line(down) => {
                let x = *self.goal_x.get_or_insert_with(|| layout.caret_rect(at).x);
                let line = layout.line_of(at);
                let last = layout.line_count().saturating_sub(1);
                if down && line >= last {
                    text.len()
                } else if !down && line == 0 {
                    0
                } else {
                    let target = if down { line + 1 } else { line - 1 };
                    self.snap(seg, layout.offset_on_line(target, x))
                }
            }
            Motion::Page(down) => {
                let caret = layout.caret_rect(at);
                let x = *self.goal_x.get_or_insert(caret.x);
                let height = layout.viewport_height();
                let y = caret.y + caret.height / 2.0 + if down { height } else { -height };
                self.snap(seg, layout.offset_at_point(Point { x, y }))
            }
        }
    }

    /// The platform's next word position: the next word's end on Apple
    /// platforms, the next word's start elsewhere (I3).
    fn next_word(&self, seg: &impl Segmenter, at: usize) -> usize {
        if is_apple(self.config.os) {
            next_word_end(seg, &self.value, at)
        } else {
            next_word_start(seg, &self.value, at)
        }
    }

    fn snap(&self, seg: &impl Segmenter, offset: usize) -> usize {
        floor_grapheme(seg, &self.value, offset)
    }

    fn delete(
        &mut self,
        removal: Removal,
        t: f64,
        seg: &impl Segmenter,
        layout: &impl TextLayoutQuery,
    ) -> EditOutcome {
        let (start, end) = self.selection_range();
        let (from, to) = if start != end {
            (start, end)
        } else {
            let text = self.value.as_str();
            let at = self.focus;
            match removal {
                Removal::Grapheme(true) => (at, next_grapheme(seg, text, at)),
                Removal::Grapheme(false) => (prev_grapheme(seg, text, at), at),
                Removal::Word(true) => (at, self.next_word(seg, at)),
                Removal::Word(false) => (prev_word_start(seg, text, at), at),
                Removal::Line(forward) => {
                    let (s, e) = layout.line_bounds(layout.line_of(at));
                    if forward { (at, self.snap(seg, e).max(at)) } else { (self.snap(seg, s).min(at), at) }
                }
            }
        };
        let (from, to) = if start == end {
            self.active_mask().map_or((from, to), |mask| {
                mask.deletion(
                    &self.value,
                    from,
                    to,
                    matches!(removal, Removal::Grapheme(true) | Removal::Word(true) | Removal::Line(true)),
                    seg,
                )
            })
        } else {
            (from, to)
        };
        let mut outcome = EditOutcome::used();
        if from < to {
            let before = self.state();
            if let Some((value, caret)) = self.masked_edit(from, to, "", seg) {
                let mut edited = self.adopt_edit(before, value, caret, t, true, seg);
                edited.consumed = true;
                return edited;
            }
            self.value.replace_range(from..to, "");
            self.anchor = from;
            self.focus = from;
            self.record(before, t, true);
            self.touch_caret(t);
            outcome.value_changed = true;
            outcome.selection_changed = true;
        }
        outcome
    }

    fn record(&mut self, before: State, t: f64, typing: bool) {
        self.goal_x = None;
        self.drag = None;
        if !self.own_undo() {
            return;
        }
        self.redo.clear();
        let after = self.state();
        let merges = typing && self.merge_from.is_some_and(|last| t >= last && t - last <= TYPING_MERGE_MS);
        match self.undo.last_mut() {
            Some(step) if merges => step.after = after,
            _ => {
                self.undo.push(Step { before, after });
                if self.undo.len() > HISTORY_STEPS {
                    self.undo.remove(0);
                }
            }
        }
        self.merge_from = if typing { Some(t) } else { None };
    }

    fn undo(&mut self, t: f64) -> EditOutcome {
        let Some(step) = self.undo.pop() else { return EditOutcome::default() };
        self.restore(step.before.clone());
        self.redo.push(step);
        self.merge_from = None;
        self.touch_caret(t);
        EditOutcome { value_changed: true, selection_changed: true, ..EditOutcome::used() }
    }

    fn redo(&mut self, t: f64) -> EditOutcome {
        let Some(step) = self.redo.pop() else { return EditOutcome::default() };
        self.restore(step.after.clone());
        self.undo.push(step);
        self.merge_from = None;
        self.touch_caret(t);
        EditOutcome { value_changed: true, selection_changed: true, ..EditOutcome::used() }
    }

    /// Selects the whole value (`mod+a`, the `select-all` input and the
    /// edit menu's command).
    pub fn select_all(&mut self, t: f64) -> EditOutcome {
        if !self.focused || !self.config.editable {
            return EditOutcome::default();
        }
        self.merge_from = None;
        self.goal_x = None;
        self.touch_caret(t);
        let mut outcome = self.set_selection(0, self.value.len());
        outcome.consumed = true;
        outcome
    }

    /// Inserts user text through the input pipeline (I5) in place of the
    /// selection. Only in an editing session.
    pub fn insert_text(
        &mut self,
        text: &str,
        source: InsertSource,
        t: f64,
        u: &(impl Segmenter + CharData),
    ) -> EditOutcome {
        if !self.editing() {
            return EditOutcome::default();
        }
        let (start, end) = self.selection_range();
        self.replace(start, end, text, source == InsertSource::Typing, t, u)
    }

    /// Replaces `[start, end)` with pipeline-formatted `text` and puts the
    /// caret after it.
    fn replace(
        &mut self,
        start: usize,
        end: usize,
        text: &str,
        typing: bool,
        t: f64,
        u: &(impl Segmenter + CharData),
    ) -> EditOutcome {
        let mut inserted = self.format(text, u);
        if let Some((value, caret)) = self.masked_edit(start, end, &inserted, u) {
            let head = u.nfc(&value[..caret]);
            let suffix = &value[caret..];
            let normalized = u.nfc(&value);
            let caret = if normalized.starts_with(&head) {
                head.len()
            } else if normalized.ends_with(suffix) {
                normalized.len() - suffix.len()
            } else {
                normalized.len()
            };
            return self.adopt_edit(self.state(), normalized, caret, t, typing, u);
        }
        if let Some(max) = self.config.max_length {
            let kept = grapheme_count(u, &self.value[..start]) + grapheme_count(u, &self.value[end..]);
            let allowed = (max as usize).saturating_sub(kept);
            inserted.truncate(grapheme_offset(u, &inserted, allowed));
        }
        if inserted.is_empty() && start == end {
            return EditOutcome::default();
        }
        let before = self.state();
        let mut head = String::with_capacity(start + inserted.len());
        head.push_str(&self.value[..start]);
        head.push_str(&inserted);
        let head = u.nfc(&head);
        let suffix = &self.value[end..];
        let mut joined = String::with_capacity(head.len() + suffix.len());
        joined.push_str(&head);
        joined.push_str(suffix);
        let value = u.nfc(&joined);
        let caret = if value.starts_with(&head) {
            head.len()
        } else if value.ends_with(suffix) {
            value.len() - suffix.len()
        } else {
            value.len()
        };
        self.adopt_edit(before, value, caret, t, typing, u)
    }

    /// Pipeline steps 1–2 (I5): newlines, then case. The caller applies
    /// max-length, which depends on the kept text.
    fn format(&self, text: &str, chars: &impl CharData) -> String {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let line = self.config.kind == InputKind::Line;
        text.chars()
            .map(|c| if line && c == '\n' { ' ' } else { c })
            .map(|c| match self.config.case {
                Some(Case::Upper) => chars.simple_uppercase(c),
                Some(Case::Lower) => chars.simple_lowercase(c),
                None => c,
            })
            .collect()
    }

    /// A shell text event (09 §6.2). `layout` serves line deletions.
    pub fn text_event(
        &mut self,
        event: &TextEvent,
        t: f64,
        u: &(impl Segmenter + CharData),
        layout: &impl TextLayoutQuery,
    ) -> EditOutcome {
        if !(self.editing()
            || matches!(event, TextEvent::Select { .. }) && self.focused && self.config.editable)
        {
            return EditOutcome::default();
        }
        match event {
            TextEvent::Insert { text } => {
                let mut outcome = self.finish_composition(t, u);
                outcome = merge(outcome, self.insert_text(text, InsertSource::Typing, t, u));
                outcome.consumed = true;
                outcome
            }
            TextEvent::Delete { direction, unit } => {
                let forward = *direction == DeleteDirection::Forward;
                let removal = match unit {
                    DeleteUnit::Grapheme => Removal::Grapheme(forward),
                    DeleteUnit::Word => Removal::Word(forward),
                    DeleteUnit::Line => Removal::Line(forward),
                };
                self.composition = None;
                self.delete(removal, t, u, layout)
            }
            TextEvent::Compose { text, cursor } => {
                if self.config.secure {
                    return EditOutcome::default();
                }
                let (start, end) = match &self.composition {
                    Some(c) => (c.start, c.end),
                    None => self.selection_range(),
                };
                let cursor = from_code_points(text, *cursor);
                self.composition = Some(Composition { start, end, text: text.clone(), cursor });
                self.touch_caret(t);
                EditOutcome { selection_changed: true, ..EditOutcome::used() }
            }
            TextEvent::ComposeEnd { text } => {
                if self.config.secure {
                    return EditOutcome::default();
                }
                let (start, end) = match self.composition.take() {
                    Some(c) => (c.start, c.end),
                    None => self.selection_range(),
                };
                let mut outcome = self.replace(start, end, text, true, t, u);
                outcome.selection_changed = true;
                outcome.consumed = true;
                outcome
            }
            TextEvent::ComposeCancel => {
                let had = self.composition.take().is_some();
                EditOutcome { consumed: had, selection_changed: had, ..EditOutcome::default() }
            }
            TextEvent::Replace { range, text } => {
                self.composition = None;
                let (start, end) = self.byte_range(u, *range);
                let old_len = self.value.len();
                let (anchor, focus) = (self.anchor, self.focus);
                let mut outcome = self.replace(start, end, text, true, t, u);
                if outcome.value_changed {
                    // The replacement ends at the caret `replace` set; the
                    // old selection keeps its place relative to the range.
                    let replaced_end = self.focus;
                    let new_len = self.value.len();
                    let shift = |offset: usize| {
                        if offset >= end {
                            (offset + new_len).saturating_sub(old_len)
                        } else if offset > start {
                            replaced_end
                        } else {
                            offset
                        }
                    };
                    let (a, f) = (shift(anchor), shift(focus));
                    self.anchor = floor_grapheme(u, &self.value, a);
                    self.focus = floor_grapheme(u, &self.value, f);
                }
                outcome.consumed = true;
                outcome
            }
            TextEvent::Select { range } => {
                self.composition = None;
                let (start, end) = self.byte_range(u, *range);
                self.merge_from = None;
                self.touch_caret(t);
                let mut outcome = self.set_selection(start, end);
                outcome.consumed = true;
                outcome
            }
        }
    }

    /// A code point range snapped outward to grapheme boundaries.
    fn byte_range(&self, seg: &impl Segmenter, range: TextRange) -> (usize, usize) {
        let (a, b) = (range.start.min(range.end), range.start.max(range.end));
        let start = floor_grapheme(seg, &self.value, from_code_points(&self.value, a));
        let end = ceil_grapheme(seg, &self.value, from_code_points(&self.value, b));
        (start, end)
    }

    /// Ends a running composition by committing its preedit through the
    /// pipeline. The core ends it, not the shell's IME, so the shell is
    /// told to drop its composition (09 §6.1 item 5).
    fn finish_composition(&mut self, t: f64, u: &(impl Segmenter + CharData)) -> EditOutcome {
        let Some(c) = self.composition.take() else { return EditOutcome::default() };
        self.reset_pending = true;
        let mut outcome = self.replace(c.start, c.end, &c.text, true, t, u);
        outcome.selection_changed = true;
        outcome
    }

    /// A clipboard command's default for the focused input (M4). `text` is
    /// the pasted plain text the input carried. `copy` and `cut` return
    /// the text to write; an unused command is not consumed, so copy can
    /// fall back to the window's text selection.
    pub fn clipboard(
        &mut self,
        command: ClipboardCommand,
        text: Option<&str>,
        t: f64,
        u: &(impl Segmenter + CharData),
    ) -> EditOutcome {
        if !self.focused || !self.config.editable {
            return EditOutcome::default();
        }
        let mut outcome = self.finish_composition(t, u);
        let (start, end) = self.selection_range();
        let selected = self.selected_text().map(str::to_owned);
        match command {
            ClipboardCommand::Copy => {
                if let Some(copy) = selected {
                    outcome.copy = Some(copy);
                    outcome.consumed = true;
                }
            }
            ClipboardCommand::Cut => {
                if let (Some(copy), true) = (selected, self.editing()) {
                    let before = self.state();
                    if let Some((value, caret)) = self.masked_edit(start, end, "", u) {
                        outcome = merge(outcome, self.adopt_edit(before, value, caret, t, false, u));
                    } else {
                        self.value.replace_range(start..end, "");
                        self.anchor = start;
                        self.focus = start;
                        self.record(before, t, false);
                        self.touch_caret(t);
                        outcome.value_changed = true;
                        outcome.selection_changed = true;
                    }
                    outcome.consumed = true;
                    outcome.copy = Some(copy);
                }
            }
            ClipboardCommand::Paste => {
                if let (Some(text), true) = (text, self.editing()) {
                    outcome = merge(outcome, self.insert_text(text, InsertSource::Paste, t, u));
                    outcome.consumed = true;
                }
            }
        }
        outcome
    }

    /// A primary mouse or pen press inside the input (I3 Pointer).
    /// `point` is in the input's local px.
    pub fn pointer_press(
        &mut self,
        point: Point,
        count: u32,
        shift: bool,
        t: f64,
        u: &(impl Segmenter + CharData),
        layout: &impl TextLayoutQuery,
    ) -> EditOutcome {
        let unit = match count {
            0 | 1 => Unit::Grapheme,
            2 => Unit::Word,
            _ => Unit::Paragraph,
        };
        self.pointer_select(point, unit, shift, t, u, layout)
    }

    /// A touch tap: two taps select a word; three or more select the
    /// whole value. Composition and selection use the same edit path as
    /// an ordinary pointer press.
    pub fn pointer_tap(
        &mut self,
        point: Point,
        count: u32,
        shift: bool,
        t: f64,
        u: &(impl Segmenter + CharData),
        layout: &impl TextLayoutQuery,
    ) -> EditOutcome {
        let unit = match count {
            0 | 1 => Unit::Grapheme,
            2 => Unit::Word,
            _ => Unit::Document,
        };
        self.pointer_select(point, unit, shift, t, u, layout)
    }

    fn pointer_select(
        &mut self,
        point: Point,
        unit: Unit,
        shift: bool,
        t: f64,
        u: &(impl Segmenter + CharData),
        layout: &impl TextLayoutQuery,
    ) -> EditOutcome {
        if !self.config.editable {
            return EditOutcome::default();
        }
        let mut outcome = self.finish_composition(t, u);
        let at = self.snap(u, layout.offset_at_point(point));
        let (start, end) = self.unit_at(u, at, unit);
        self.merge_from = None;
        self.goal_x = None;
        self.touch_caret(t);
        let selection = if shift && unit == Unit::Grapheme {
            self.drag = Some((self.anchor, self.anchor, Unit::Grapheme));
            self.set_selection(self.anchor, at)
        } else {
            self.drag = Some((start, end, unit));
            self.set_selection(start, end)
        };
        outcome.selection_changed |= selection.selection_changed;
        outcome.consumed = true;
        outcome
    }

    /// The text drag-selection gesture moved (the claim of 06 §5.6). The
    /// selection extends by the unit the press chose.
    pub fn pointer_drag(
        &mut self,
        point: Point,
        t: f64,
        seg: &impl Segmenter,
        layout: &impl TextLayoutQuery,
    ) -> EditOutcome {
        let Some((origin_start, origin_end, unit)) = self.drag else { return EditOutcome::default() };
        let at = self.snap(seg, layout.offset_at_point(point));
        let (start, end) = self.unit_at(seg, at, unit);
        self.touch_caret(t);
        if start < origin_start {
            self.set_selection(origin_end, start)
        } else {
            self.set_selection(origin_start, end.max(origin_end))
        }
    }

    /// A touch handle moves one endpoint, or the whole collapsed caret.
    /// The opposite endpoint stays on the grapheme boundary captured when
    /// the handle was pressed; crossing it reverses the selection.
    pub fn pointer_handle(
        &mut self,
        point: Point,
        anchor: Option<usize>,
        t: f64,
        u: &(impl Segmenter + CharData),
        layout: &impl TextLayoutQuery,
    ) -> EditOutcome {
        if !self.config.editable {
            return EditOutcome::default();
        }
        let mut outcome = self.finish_composition(t, u);
        let at = self.snap(u, layout.offset_at_point(point));
        let anchor = anchor.map_or(at, |a| self.snap(u, a));
        self.drag = None;
        self.merge_from = None;
        self.goal_x = None;
        self.touch_caret(t);
        outcome.selection_changed |= self.set_selection(anchor, at).selection_changed;
        outcome.consumed = true;
        outcome
    }

    /// The press sequence ended.
    pub fn pointer_release(&mut self) {
        self.drag = None;
    }

    /// The range of `unit` around `at`: a caret, a UAX #29 word segment,
    /// the paragraph between two newlines (the whole value of a `line`
    /// input), or the whole value.
    fn unit_at(&self, seg: &impl Segmenter, at: usize, unit: Unit) -> (usize, usize) {
        unit_range(&self.value, at, unit, self.config.kind == InputKind::Line, seg)
    }

    /// Whether the caret shows at `t` (CARET_BLINK or the `caret-blink`
    /// setting): on for a phase after each edit or caret move, then
    /// blinking; always on when the setting is 0.
    pub fn caret_visible(&self, t: f64, caret_blink: Option<f64>) -> bool {
        let phase = effective_caret_blink(caret_blink);
        if phase <= 0.0 || t <= self.blink_start {
            return true;
        }
        let k = ((t - self.blink_start) / phase).floor();
        k.rem_euclid(2.0) == 0.0
    }

    /// When the caret next toggles, for the schedule.
    pub fn caret_next_toggle(&self, t: f64, caret_blink: Option<f64>) -> Option<f64> {
        let phase = effective_caret_blink(caret_blink);
        if phase <= 0.0 || !self.focused || !self.config.editable {
            return None;
        }
        if t < self.blink_start {
            return Some(self.blink_start + phase);
        }
        let k = ((t - self.blink_start) / phase).floor();
        Some(self.blink_start + phase * (k + 1.0))
    }

    /// The text-input session message (09 §6.1). `caret` is the caret box
    /// in logical window px. Offsets are code points into the session's
    /// value, which holds the preedit in place. Reading it clears the
    /// pending `reset` of an external write or of a composition the core
    /// ended.
    pub fn session(
        &mut self,
        phase: TextInputPhase,
        caret: Rect,
        fields: SessionFields<'_>,
    ) -> TextInputSession {
        let mut value = String::new();
        let preedit = self.display(&mut value);
        let (selection, preedit) = match (preedit, &self.composition) {
            (Some((start, end)), Some(c)) => {
                let cursor = code_points(&value, c.start + c.cursor);
                (
                    TextRange { start: cursor, end: cursor },
                    Some(TextRange { start: code_points(&value, start), end: code_points(&value, end) }),
                )
            }
            _ => {
                let (start, end) = self.selection_range();
                (TextRange { start: code_points(&value, start), end: code_points(&value, end) }, None)
            }
        };
        let reset = std::mem::take(&mut self.reset_pending);
        TextInputSession {
            target: None,
            phase,
            caret,
            value,
            selection,
            preedit,
            input_type: match self.config.kind {
                InputKind::Line => TextInputType::Line,
                InputKind::Multiline => TextInputType::Multiline,
            },
            keyboard_type: fields.keyboard_type.to_string(),
            autocomplete: fields.autocomplete.map(str::to_string),
            secure: self.config.secure,
            readonly: self.config.readonly,
            editable: self.config.editable,
            reset,
        }
    }
}

fn merge(first: EditOutcome, second: EditOutcome) -> EditOutcome {
    EditOutcome {
        consumed: first.consumed || second.consumed,
        value_changed: first.value_changed || second.value_changed,
        selection_changed: first.selection_changed || second.selection_changed,
        commit: second.commit.or(first.commit),
        copy: second.copy.or(first.copy),
    }
}

fn is_word_at(seg: &impl Segmenter, text: &str, start: usize) -> bool {
    let end = next_word_boundary(seg, text, start);
    seg.is_word_like(&text[start..end])
}

/// Back to the start of the previous word, skipping spaces and
/// punctuation.
fn prev_word_start(seg: &impl Segmenter, text: &str, at: usize) -> usize {
    let mut p = at;
    loop {
        p = prev_word_boundary(seg, text, p);
        if p == 0 || is_word_at(seg, text, p) {
            return p;
        }
    }
}

/// Forward to the end of the next word (Apple).
fn next_word_end(seg: &impl Segmenter, text: &str, at: usize) -> usize {
    let mut p = at;
    while p < text.len() {
        let word = is_word_at(seg, text, p);
        p = next_word_boundary(seg, text, p);
        if word {
            break;
        }
    }
    p
}

/// Forward to the start of the next word (other platforms).
fn next_word_start(seg: &impl Segmenter, text: &str, at: usize) -> usize {
    let mut p = at;
    loop {
        p = next_word_boundary(seg, text, p);
        if p >= text.len() || is_word_at(seg, text, p) {
            return p;
        }
    }
}

/// The same native UAX #29/paragraph unit used by inputs and TX13 content.
pub(crate) fn selection_at(text: &str, at: usize, count: u32, seg: &impl Segmenter) -> (usize, usize) {
    let unit = match count {
        0 | 1 => Unit::Grapheme,
        2 => Unit::Word,
        _ => Unit::Paragraph,
    };
    unit_range(text, at, unit, false, seg)
}
fn unit_range(text: &str, at: usize, unit: Unit, line: bool, seg: &impl Segmenter) -> (usize, usize) {
    match unit {
        Unit::Grapheme => (at, at),
        Unit::Word => {
            if text.is_empty() {
                return (0, 0);
            }
            if at >= text.len() {
                return (prev_word_boundary(seg, text, at), text.len());
            }
            let end = next_word_boundary(seg, text, at);
            (prev_word_boundary(seg, text, end), end)
        }
        Unit::Paragraph => {
            if line {
                return (0, text.len());
            }
            let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
            let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
            (start, end)
        }
        Unit::Document => (0, text.len()),
    }
}

#[cfg(test)]
impl TextInput {
    pub(crate) fn oracle_snapshot(&self) -> crate::runtime::OracleValue {
        use crate::engine::oracle::tag;
        use crate::runtime::oracle::{boolean, optional, real, record, sequence, text, uint};
        fn state(s: &State) -> crate::runtime::OracleValue {
            record([
                ("value", text(&s.value)),
                ("anchor", uint(s.anchor as u64)),
                ("focus", uint(s.focus as u64)),
            ])
        }
        fn steps(s: &[Step]) -> crate::runtime::OracleValue {
            sequence(s.iter().map(|s| record([("before", state(&s.before)), ("after", state(&s.after))])))
        }
        let c = &self.config;
        record([
            (
                "config",
                record([
                    ("kind", tag(c.kind)),
                    ("editable", boolean(c.editable)),
                    ("readonly", boolean(c.readonly)),
                    ("secure", boolean(c.secure)),
                    ("case", optional(c.case, tag)),
                    ("max-length", optional(c.max_length, |v| uint(u64::from(v)))),
                    ("own-undo", boolean(c.own_undo)),
                    ("rtl", boolean(c.rtl)),
                    ("os", tag(c.os)),
                ]),
            ),
            ("value", text(&self.value)),
            ("mask", optional(self.mask.as_ref(), |m| text(m.source()))),
            ("anchor", uint(self.anchor as u64)),
            ("focus", uint(self.focus as u64)),
            (
                "composition",
                optional(self.composition.as_ref(), |c| {
                    record([
                        ("start", uint(c.start as u64)),
                        ("end", uint(c.end as u64)),
                        ("text", text(&c.text)),
                        ("cursor", uint(c.cursor as u64)),
                    ])
                }),
            ),
            ("goal-x", optional(self.goal_x, |v| uint(u64::from(v.to_bits())))),
            ("undo", steps(&self.undo)),
            ("redo", steps(&self.redo)),
            ("merge-from", optional(self.merge_from, real)),
            ("focused", boolean(self.focused)),
            ("focused-before", boolean(self.focused_before)),
            ("session-value", text(&self.session_value)),
            ("reset-pending", boolean(self.reset_pending)),
            ("blink-start", real(self.blink_start)),
            (
                "drag",
                optional(self.drag, |(a, b, u)| {
                    record([("anchor", uint(a as u64)), ("focus", uint(b as u64)), ("unit", tag(u))])
                }),
            ),
        ])
    }
}

#[cfg(test)]
mod tests {
    use desen_frame::Modifiers;

    use super::super::testing::FakeUnicode;
    use super::*;

    const U: FakeUnicode = FakeUnicode;

    /// Monospace layout: 10 px per char, 20 px lines, hard breaks only.
    struct Layout {
        text: String,
    }

    impl Layout {
        fn of(input: &TextInput) -> Self {
            let mut text = String::new();
            input.display(&mut text);
            Layout { text }
        }

        fn line_start(&self, line: usize) -> usize {
            if line == 0 {
                return 0;
            }
            self.text.match_indices('\n').nth(line - 1).map_or(self.text.len(), |(i, _)| i + 1)
        }
    }

    impl TextLayoutQuery for Layout {
        fn caret_rect(&self, offset: usize) -> Rect {
            let line = self.line_of(offset);
            let col = self.text[self.line_start(line)..offset].chars().count();
            Rect::new(col as f32 * 10.0, line as f32 * 20.0, 2.0, 20.0)
        }
        fn line_count(&self) -> usize {
            self.text.matches('\n').count() + 1
        }
        fn line_of(&self, offset: usize) -> usize {
            self.text[..offset.min(self.text.len())].matches('\n').count()
        }
        fn line_bounds(&self, line: usize) -> (usize, usize) {
            let start = self.line_start(line);
            let end = self.text[start..].find('\n').map_or(self.text.len(), |i| start + i);
            (start, end)
        }
        fn offset_on_line(&self, line: usize, x: f32) -> usize {
            let (start, end) = self.line_bounds(line);
            let col = (x / 10.0).round().max(0.0) as usize;
            self.text[start..end].char_indices().nth(col).map_or(end, |(i, _)| start + i)
        }
        fn offset_at_point(&self, point: Point) -> usize {
            let line = ((point.y / 20.0).floor().max(0.0) as usize).min(self.line_count() - 1);
            self.offset_on_line(line, point.x)
        }
        fn viewport_height(&self) -> f32 {
            40.0
        }
    }

    fn config(kind: InputKind, os: Os) -> InputConfig {
        InputConfig {
            kind,
            editable: true,
            readonly: false,
            secure: false,
            case: None,
            max_length: None,
            own_undo: true,
            rtl: false,
            os,
        }
    }

    fn input(value: &str, kind: InputKind, os: Os) -> TextInput {
        let mut input = TextInput::new(value, config(kind, os));
        input.focus_gained(0.0, false);
        input
    }

    fn line(value: &str) -> TextInput {
        input(value, InputKind::Line, Os::Linux)
    }

    fn mods(shift: bool, alt: bool, ctrl: bool, cmd: bool) -> Modifiers {
        Modifiers { shift, alt, ctrl, cmd }
    }

    fn press(key: &str, modifiers: Modifiers) -> KeyInput {
        let text = match key {
            "Space" => Some(" ".to_string()),
            _ if key.chars().count() == 1 => Some(key.to_string()),
            _ => None,
        };
        KeyInput {
            kind: KeyPhase::Down,
            key: key.to_string(),
            physical: key.to_string(),
            text,
            repeat: false,
            modifiers,
            clipboard: None,
        }
    }

    fn key(input: &mut TextInput, name: &str, modifiers: Modifiers, t: f64) -> EditOutcome {
        let layout = Layout::of(input);
        input.key(&press(name, modifiers), t, &U, &layout)
    }

    fn plain(input: &mut TextInput, name: &str) -> EditOutcome {
        key(input, name, Modifiers::default(), 0.0)
    }

    fn typed(input: &mut TextInput, text: &str, t: f64) {
        for c in text.chars() {
            let mut k = press(&c.to_string(), Modifiers::default());
            k.text = Some(c.to_string());
            let layout = Layout::of(input);
            input.key(&k, t, &U, &layout);
        }
    }

    const NONE: Modifiers = Modifiers { shift: false, alt: false, ctrl: false, cmd: false };
    const SHIFT: Modifiers = Modifiers { shift: true, alt: false, ctrl: false, cmd: false };

    #[test]
    fn typing_inserts_at_the_caret() {
        let mut i = line("ac");
        assert_eq!(i.selection(), (2, 2));
        plain(&mut i, "ArrowLeft");
        let outcome = plain(&mut i, "b");
        assert!(outcome.consumed && outcome.value_changed && outcome.selection_changed);
        assert_eq!((i.value(), i.selection()), ("abc", (2, 2)));
        let outcome = plain(&mut i, "Space");
        assert!(outcome.consumed);
        assert_eq!(i.value(), "ab c");
    }

    #[test]
    fn non_editing_keys_pass() {
        let mut i = line("abc");
        for (name, m) in
            [("Tab", NONE), ("Escape", NONE), ("F2", NONE), ("c", mods(false, false, true, false))]
        {
            assert!(!key(&mut i, name, m, 0.0).consumed, "{name}");
        }
        assert!(!key(&mut i, "Enter", mods(false, false, true, false), 0.0).consumed);
        assert!(!plain(&mut i, "ArrowUp").consumed);
        assert!(!plain(&mut i, "PageDown").consumed);
        let mut release = press("a", NONE);
        release.kind = KeyPhase::Up;
        let layout = Layout::of(&i);
        assert!(!i.key(&release, 0.0, &U, &layout).consumed);
    }

    #[test]
    fn readonly_keeps_caret_keys_and_select_all_only() {
        let mut i = line("abc");
        i.set_config(InputConfig { readonly: true, ..*i.config() }, 0.0, &U);
        assert!(!i.editing());
        assert!(!plain(&mut i, "x").consumed);
        assert!(!plain(&mut i, "Backspace").consumed);
        assert!(!plain(&mut i, "Enter").consumed);
        assert!(plain(&mut i, "ArrowLeft").consumed);
        assert!(key(&mut i, "a", mods(false, false, true, false), 0.0).consumed);
        assert_eq!(i.selection(), (0, 3));
        assert_eq!(i.value(), "abc");
        let mut i = line("abc");
        i.set_config(InputConfig { editable: false, ..*i.config() }, 0.0, &U);
        assert!(!plain(&mut i, "ArrowLeft").consumed);
    }

    #[test]
    fn arrows_move_by_grapheme_and_collapse_selections() {
        let mut i = line("ae\u{301}b");
        plain(&mut i, "ArrowLeft");
        plain(&mut i, "ArrowLeft");
        assert_eq!(i.selection(), (1, 1));
        key(&mut i, "ArrowRight", SHIFT, 0.0);
        assert_eq!(i.selection(), (1, 4));
        plain(&mut i, "ArrowLeft");
        assert_eq!(i.selection(), (1, 1));
        key(&mut i, "ArrowRight", SHIFT, 0.0);
        plain(&mut i, "ArrowRight");
        assert_eq!(i.selection(), (4, 4));
        plain(&mut i, "Home");
        assert_eq!(i.selection(), (0, 0));
        assert!(plain(&mut i, "ArrowLeft").consumed);
        assert_eq!(i.selection(), (0, 0));
    }

    #[test]
    fn rtl_arrows_are_visual() {
        let mut i = line("abc");
        i.set_config(InputConfig { rtl: true, ..*i.config() }, 0.0, &U);
        plain(&mut i, "Home");
        plain(&mut i, "ArrowLeft");
        assert_eq!(i.selection(), (1, 1));
    }

    #[test]
    fn word_motion_follows_the_platform() {
        let text = "one two, three";
        let mut mac = input(text, InputKind::Line, Os::Macos);
        let alt = mods(false, true, false, false);
        key(&mut mac, "Home", NONE, 0.0);
        key(&mut mac, "ArrowRight", alt, 0.0);
        assert_eq!(mac.selection().1, 3);
        key(&mut mac, "ArrowRight", alt, 0.0);
        assert_eq!(mac.selection().1, 7);
        key(&mut mac, "ArrowLeft", alt, 0.0);
        assert_eq!(mac.selection().1, 4);
        let mut win = input(text, InputKind::Line, Os::Windows);
        let ctrl = mods(false, false, true, false);
        key(&mut win, "Home", NONE, 0.0);
        key(&mut win, "ArrowRight", ctrl, 0.0);
        assert_eq!(win.selection().1, 4);
        key(&mut win, "ArrowRight", ctrl, 0.0);
        assert_eq!(win.selection().1, 9);
        key(&mut win, "ArrowRight", ctrl, 0.0);
        assert_eq!(win.selection().1, 14);
        key(&mut win, "ArrowLeft", ctrl, 0.0);
        assert_eq!(win.selection().1, 9);
        key(&mut win, "ArrowLeft", mods(true, false, true, false), 0.0);
        assert_eq!(win.selection(), (9, 4));
        // The other platform's word modifier is not a binding.
        assert!(!key(&mut win, "ArrowLeft", alt, 0.0).consumed);
    }

    #[test]
    fn line_and_document_edges() {
        let text = "ab\ncd\nef";
        let mut mac = input(text, InputKind::Multiline, Os::Macos);
        let cmd = mods(false, false, false, true);
        key(&mut mac, "ArrowUp", cmd, 0.0);
        assert_eq!(mac.selection(), (0, 0));
        plain(&mut mac, "ArrowDown");
        key(&mut mac, "ArrowRight", cmd, 0.0);
        assert_eq!(mac.selection(), (5, 5));
        key(&mut mac, "ArrowLeft", cmd, 0.0);
        assert_eq!(mac.selection(), (3, 3));
        key(&mut mac, "End", cmd, 0.0);
        assert_eq!(mac.selection(), (8, 8));
        let mut win = input(text, InputKind::Multiline, Os::Windows);
        let ctrl = mods(false, false, true, false);
        key(&mut win, "Home", ctrl, 0.0);
        assert_eq!(win.selection(), (0, 0));
        plain(&mut win, "End");
        assert_eq!(win.selection(), (2, 2));
        key(&mut win, "End", mods(true, false, true, false), 0.0);
        assert_eq!(win.selection(), (2, 8));
        assert!(!key(&mut win, "ArrowUp", mods(false, false, false, true), 0.0).consumed);
    }

    #[test]
    fn vertical_moves_keep_the_goal_x() {
        let mut i = input("abcd\na\nabcd", InputKind::Multiline, Os::Linux);
        key(&mut i, "Home", mods(false, false, true, false), 0.0);
        plain(&mut i, "ArrowRight");
        plain(&mut i, "ArrowRight");
        plain(&mut i, "ArrowRight");
        plain(&mut i, "ArrowDown");
        assert_eq!(i.selection(), (6, 6));
        plain(&mut i, "ArrowDown");
        assert_eq!(i.selection(), (10, 10));
        plain(&mut i, "ArrowDown");
        assert_eq!(i.selection(), (11, 11));
        key(&mut i, "Home", mods(false, false, true, false), 0.0);
        plain(&mut i, "ArrowUp");
        assert_eq!(i.selection(), (0, 0));
        plain(&mut i, "PageDown");
        assert_eq!(i.selection(), (7, 7));
    }

    #[test]
    fn deletion_units() {
        let mut i = line("ab e\u{301}");
        assert!(plain(&mut i, "Backspace").value_changed);
        assert_eq!(i.value(), "ab ");
        plain(&mut i, "Home");
        plain(&mut i, "Delete");
        assert_eq!(i.value(), "b ");
        let mut i = line("one two");
        key(&mut i, "Backspace", mods(false, false, true, false), 0.0);
        assert_eq!(i.value(), "one ");
        let mut i = line("one two");
        plain(&mut i, "Home");
        key(&mut i, "Delete", mods(false, false, true, false), 0.0);
        assert_eq!(i.value(), "two");
        let mut mac = input("one two", InputKind::Line, Os::Macos);
        key(&mut mac, "Home", NONE, 0.0);
        key(&mut mac, "Delete", mods(false, true, false, false), 0.0);
        assert_eq!(mac.value(), " two");
        key(&mut mac, "End", NONE, 0.0);
        key(&mut mac, "Backspace", mods(false, false, false, true), 0.0);
        assert_eq!(mac.value(), "");
        let mut i = line("abc");
        key(&mut i, "ArrowLeft", SHIFT, 0.0);
        key(&mut i, "ArrowLeft", SHIFT, 0.0);
        plain(&mut i, "Delete");
        assert_eq!((i.value(), i.selection()), ("a", (1, 1)));
        let outcome = plain(&mut i, "Delete");
        assert!(outcome.consumed && !outcome.value_changed);
    }

    #[test]
    fn enter_commits_a_line_input_and_breaks_a_multiline_one() {
        let mut i = line("a");
        plain(&mut i, "b");
        let outcome = plain(&mut i, "Enter");
        assert_eq!(
            outcome.commit,
            Some(Commit { value: "ab".into(), cause: CommitCause::Enter, changed: true })
        );
        assert!(outcome.consumed && !outcome.value_changed);
        let again = key(&mut i, "Enter", SHIFT, 0.0);
        assert_eq!(again.commit.map(|c| c.changed), Some(false));
        let mut m = input("a", InputKind::Multiline, Os::Linux);
        let outcome = key(&mut m, "Enter", SHIFT, 0.0);
        assert!(outcome.commit.is_none() && outcome.value_changed);
        assert_eq!(m.value(), "a\n");
    }

    #[test]
    fn leaving_commits_and_readonly_ends_the_session() {
        let mut i = line("a");
        plain(&mut i, "b");
        let outcome = i.focus_lost(10.0, &U);
        assert_eq!(
            outcome.commit,
            Some(Commit { value: "ab".into(), cause: CommitCause::Leave, changed: true })
        );
        assert!(!i.editing());
        assert!(i.focus_lost(20.0, &U).commit.is_none());
        i.focus_gained(30.0, true);
        assert_eq!(i.selection(), (2, 2));
        let outcome = i.set_config(InputConfig { readonly: true, ..*i.config() }, 40.0, &U);
        assert_eq!(outcome.commit.map(|c| (c.cause, c.changed)), Some((CommitCause::Leave, false)));
    }

    #[test]
    fn first_keyboard_focus_puts_the_caret_at_the_end() {
        let mut i = TextInput::new("abc", config(InputKind::Line, Os::Linux));
        i.focus_gained(0.0, true);
        assert_eq!(i.selection(), (0, 0));
        let mut i = TextInput::new("abc", config(InputKind::Line, Os::Linux));
        assert!(i.focus_gained(0.0, false).selection_changed);
        assert_eq!(i.selection(), (3, 3));
    }

    #[test]
    fn the_pipeline_formats_insertions() {
        let mut i = line("");
        i.insert_text("a\r\nb\rc\n", InsertSource::Paste, 0.0, &U);
        assert_eq!(i.value(), "a b c ");
        let mut m = input("", InputKind::Multiline, Os::Linux);
        m.insert_text("a\r\nb", InsertSource::Paste, 0.0, &U);
        assert_eq!(m.value(), "a\nb");
        let mut upper = line("");
        upper.set_config(InputConfig { case: Some(Case::Upper), ..*upper.config() }, 0.0, &U);
        typed(&mut upper, "ab", 0.0);
        assert_eq!(upper.value(), "AB");
        let mut capped = line("ab");
        capped.set_config(InputConfig { max_length: Some(3), ..*capped.config() }, 0.0, &U);
        capped.insert_text("ce\u{301}d", InsertSource::Paste, 0.0, &U);
        assert_eq!(capped.value(), "abc");
        let outcome = capped.insert_text("x", InsertSource::Typing, 0.0, &U);
        assert!(!outcome.value_changed);
        key(&mut capped, "ArrowLeft", SHIFT, 0.0);
        capped.insert_text("xyz", InsertSource::Typing, 0.0, &U);
        assert_eq!(capped.value(), "abx");
    }

    #[test]
    fn insertions_are_normalized_to_nfc() {
        let mut i = line("e");
        i.insert_text("\u{301}", InsertSource::Typing, 0.0, &U);
        assert_eq!(i.value(), "\u{e9}");
        assert_eq!(i.selection(), (2, 2));
        let mut i = line("xy");
        plain(&mut i, "ArrowLeft");
        i.insert_text("e\u{301}", InsertSource::Typing, 0.0, &U);
        assert_eq!((i.value(), i.selection()), ("x\u{e9}y", (3, 3)));
    }

    #[test]
    fn typing_merges_into_one_undo_step() {
        let mut i = line("");
        typed(&mut i, "ab", 0.0);
        typed(&mut i, "c", 900.0);
        typed(&mut i, "d", 2000.0);
        let ctrl = mods(false, false, true, false);
        assert!(key(&mut i, "z", ctrl, 2100.0).value_changed);
        assert_eq!(i.value(), "abc");
        key(&mut i, "z", ctrl, 2200.0);
        assert_eq!(i.value(), "");
        assert!(!key(&mut i, "z", ctrl, 2300.0).consumed);
        key(&mut i, "z", mods(true, false, true, false), 2400.0);
        assert_eq!(i.value(), "abc");
        key(&mut i, "y", ctrl, 2500.0);
        assert_eq!(i.value(), "abcd");
        assert!(!key(&mut i, "y", ctrl, 2600.0).consumed);
    }

    #[test]
    fn caret_moves_and_pastes_split_steps() {
        let mut i = line("");
        typed(&mut i, "ab", 0.0);
        plain(&mut i, "ArrowLeft");
        typed(&mut i, "x", 10.0);
        i.clipboard(ClipboardCommand::Paste, Some("P"), 20.0, &U);
        typed(&mut i, "y", 30.0);
        let ctrl = mods(false, false, true, false);
        let undo = |i: &mut TextInput| {
            key(i, "z", ctrl, 40.0);
            i.value().to_string()
        };
        assert_eq!(undo(&mut i), "axPb");
        assert_eq!(undo(&mut i), "axb");
        assert_eq!(undo(&mut i), "ab");
        assert_eq!(undo(&mut i), "");
        typed(&mut i, "q", 50.0);
        assert!(!key(&mut i, "z", mods(true, false, true, false), 60.0).consumed);
    }

    #[test]
    fn apple_history_keys_and_disabled_own_undo() {
        let mut mac = input("", InputKind::Line, Os::Macos);
        typed(&mut mac, "a", 0.0);
        let cmd = mods(false, false, false, true);
        key(&mut mac, "z", cmd, 10.0);
        assert_eq!(mac.value(), "");
        key(&mut mac, "z", mods(true, false, false, true), 20.0);
        assert_eq!(mac.value(), "a");
        assert!(!key(&mut mac, "y", mods(false, false, true, false), 30.0).consumed);
        let mut bound = line("");
        bound.set_config(InputConfig { own_undo: false, ..*bound.config() }, 0.0, &U);
        typed(&mut bound, "a", 0.0);
        assert!(!key(&mut bound, "z", mods(false, false, true, false), 10.0).consumed);
        assert_eq!(bound.value(), "a");
    }

    #[test]
    fn composition_shows_a_preedit_until_it_ends() {
        let mut i = line("ab");
        plain(&mut i, "ArrowLeft");
        let layout = Layout::of(&i);
        let compose = TextEvent::Compose { text: "ka".into(), cursor: 1 };
        let outcome = i.text_event(&compose, 0.0, &U, &layout);
        assert!(outcome.consumed && !outcome.value_changed);
        assert_eq!(i.value(), "ab");
        let mut display = String::new();
        assert_eq!(i.display(&mut display), Some((1, 3)));
        assert_eq!(display, "akab");
        assert_eq!(i.display_caret(), 2);
        let end = TextEvent::ComposeEnd { text: "か".into() };
        assert!(i.text_event(&end, 10.0, &U, &layout).value_changed);
        assert_eq!((i.value(), i.selection()), ("aかb", (4, 4)));
        assert_eq!(i.preedit(), None);
        i.text_event(&compose, 20.0, &U, &layout);
        let outcome = i.text_event(&TextEvent::ComposeCancel, 30.0, &U, &layout);
        assert!(outcome.consumed && !outcome.value_changed);
        assert_eq!((i.value(), i.selection()), ("aかb", (4, 4)));
    }

    #[test]
    fn enter_during_composition_only_confirms_it() {
        let mut i = line("");
        let layout = Layout::of(&i);
        i.text_event(&TextEvent::Compose { text: "n".into(), cursor: 1 }, 0.0, &U, &layout);
        let outcome = plain(&mut i, "Enter");
        assert!(outcome.consumed && outcome.value_changed && outcome.commit.is_none());
        assert_eq!(i.value(), "n");
        i.text_event(&TextEvent::Compose { text: "x".into(), cursor: 1 }, 0.0, &U, &layout);
        let outcome = i.focus_lost(10.0, &U);
        assert_eq!(i.value(), "nx");
        assert_eq!(outcome.commit.map(|c| c.value), Some("nx".to_string()));
        let mut secure = line("");
        secure.set_config(InputConfig { secure: true, ..*secure.config() }, 0.0, &U);
        let outcome =
            secure.text_event(&TextEvent::Compose { text: "x".into(), cursor: 1 }, 0.0, &U, &layout);
        assert!(!outcome.consumed);
        let outcome = secure.text_event(&TextEvent::ComposeEnd { text: "x".into() }, 1.0, &U, &layout);
        assert!(!outcome.consumed && !outcome.value_changed && !outcome.selection_changed);
        assert_eq!((secure.value(), secure.preedit()), ("", None), "secure IME stays disabled");
        let outcome = secure.text_event(&TextEvent::Insert { text: "x".into() }, 2.0, &U, &layout);
        assert!(outcome.consumed && outcome.value_changed, "secure ordinary typing remains enabled");
        assert_eq!(secure.value(), "x");
    }

    #[test]
    fn text_events_edit_in_code_points() {
        let mut i = line("héllo wrld");
        let layout = Layout::of(&i);
        let replace = TextEvent::Replace { range: TextRange { start: 6, end: 10 }, text: "world".into() };
        assert!(i.text_event(&replace, 0.0, &U, &layout).value_changed);
        assert_eq!((i.value(), i.selection()), ("héllo world", (12, 12)));
        let select = TextEvent::Select { range: TextRange { start: 1, end: 3 } };
        i.text_event(&select, 0.0, &U, &layout);
        assert_eq!(i.selection(), (1, 4));
        let delete = TextEvent::Delete { direction: DeleteDirection::Backward, unit: DeleteUnit::Grapheme };
        i.text_event(&delete, 0.0, &U, &layout);
        assert_eq!(i.value(), "hlo world");
        i.text_event(&TextEvent::Insert { text: "e".into() }, 0.0, &U, &layout);
        assert_eq!(i.value(), "helo world");
        let layout = Layout::of(&i);
        let delete = TextEvent::Delete { direction: DeleteDirection::Forward, unit: DeleteUnit::Line };
        i.text_event(&delete, 0.0, &U, &layout);
        assert_eq!(i.value(), "he");
        let mut readonly = line("abc");
        readonly.set_config(InputConfig { readonly: true, ..*readonly.config() }, 0.0, &U);
        assert!(!readonly.text_event(&TextEvent::Insert { text: "x".into() }, 0.0, &U, &layout).consumed);
    }

    #[test]
    fn replace_keeps_a_caret_after_the_range() {
        let mut i = line("teh cat");
        let layout = Layout::of(&i);
        let replace = TextEvent::Replace { range: TextRange { start: 0, end: 3 }, text: "the".into() };
        i.text_event(&replace, 0.0, &U, &layout);
        assert_eq!((i.value(), i.selection()), ("the cat", (7, 7)));
        let replace = TextEvent::Replace { range: TextRange { start: 4, end: 7 }, text: "dog!".into() };
        i.text_event(&replace, 0.0, &U, &layout);
        assert_eq!((i.value(), i.selection()), ("the dog!", (8, 8)));
    }

    #[test]
    fn clipboard_defaults() {
        let mut i = line("secret");
        assert_eq!(i.clipboard(ClipboardCommand::Copy, None, 0.0, &U), EditOutcome::default());
        i.select_all(0.0);
        let copy = i.clipboard(ClipboardCommand::Copy, None, 0.0, &U);
        assert_eq!(copy.copy.as_deref(), Some("secret"));
        let cut = i.clipboard(ClipboardCommand::Cut, None, 0.0, &U);
        assert_eq!((cut.copy.as_deref(), i.value()), (Some("secret"), ""));
        let paste = i.clipboard(ClipboardCommand::Paste, Some("a\nb"), 0.0, &U);
        assert!(paste.consumed && paste.value_changed);
        assert_eq!(i.value(), "a b");
        assert!(!i.clipboard(ClipboardCommand::Paste, None, 0.0, &U).consumed);
        let mut secure = line("pw");
        secure.set_config(InputConfig { secure: true, ..*secure.config() }, 0.0, &U);
        secure.select_all(0.0);
        assert!(secure.clipboard(ClipboardCommand::Copy, None, 0.0, &U).copy.is_none());
        assert!(!secure.clipboard(ClipboardCommand::Cut, None, 0.0, &U).consumed);
        let mut readonly = line("ro");
        readonly.set_config(InputConfig { readonly: true, ..*readonly.config() }, 0.0, &U);
        readonly.select_all(0.0);
        assert!(readonly.clipboard(ClipboardCommand::Copy, None, 0.0, &U).copy.is_some());
        assert!(!readonly.clipboard(ClipboardCommand::Cut, None, 0.0, &U).consumed);
        assert!(!readonly.clipboard(ClipboardCommand::Paste, Some("x"), 0.0, &U).consumed);
    }

    #[test]
    fn pointer_places_and_selects() {
        let mut i = input("one two\nthree", InputKind::Multiline, Os::Linux);
        let at = |x: f32, y: f32| Point { x, y };
        let press = |i: &mut TextInput, p, count, shift| {
            let layout = Layout::of(i);
            i.pointer_press(p, count, shift, 0.0, &U, &layout)
        };
        assert!(press(&mut i, at(20.0, 0.0), 1, false).consumed);
        assert_eq!(i.selection(), (2, 2));
        press(&mut i, at(60.0, 0.0), 1, true);
        assert_eq!(i.selection(), (2, 6));
        press(&mut i, at(50.0, 0.0), 2, false);
        assert_eq!(i.selection(), (4, 7));
        press(&mut i, at(10.0, 25.0), 3, false);
        assert_eq!(i.selection(), (8, 13));
        press(&mut i, at(50.0, 0.0), 2, false);
        let layout = Layout::of(&i);
        i.pointer_drag(at(0.0, 0.0), 0.0, &U, &layout);
        assert_eq!(i.selection(), (7, 0));
        i.pointer_drag(at(30.0, 20.0), 0.0, &U, &layout);
        assert_eq!(i.selection(), (4, 13));
        i.pointer_release();
        assert_eq!(i.pointer_drag(at(0.0, 0.0), 0.0, &U, &layout), EditOutcome::default());
        let mut l = line("a b");
        let layout = Layout::of(&l);
        l.pointer_press(at(0.0, 0.0), 3, false, 0.0, &U, &layout);
        assert_eq!(l.selection(), (0, 3));
    }

    #[test]
    fn external_writes_reset_the_input() {
        let mut i = line("");
        typed(&mut i, "ab", 0.0);
        let layout = Layout::of(&i);
        i.text_event(&TextEvent::Compose { text: "x".into(), cursor: 1 }, 0.0, &U, &layout);
        let outcome = i.set_value_external("hello", false, 5.0, &U);
        assert!(outcome.value_changed);
        assert_eq!((i.value(), i.selection(), i.preedit()), ("hello", (5, 5), None));
        assert!(!key(&mut i, "z", mods(false, false, true, false), 10.0).consumed);
        let fields = SessionFields { keyboard_type: "default", autocomplete: None };
        assert!(i.session(TextInputPhase::Update, Rect::default(), fields).reset);
        assert!(!i.session(TextInputPhase::Update, Rect::default(), fields).reset);
        assert_eq!(i.set_value_external("hello", false, 6.0, &U), EditOutcome::default());
        i.set_selection_graphemes(&U, TextRange { start: 1, end: 2 });
        i.set_value_external("hi", true, 7.0, &U);
        assert_eq!(i.selection(), (1, 2));
    }

    #[test]
    fn session_offsets_are_code_points() {
        let mut i = line("ağb");
        plain(&mut i, "ArrowLeft");
        let fields = SessionFields { keyboard_type: "email", autocomplete: Some("email") };
        let s = i.session(TextInputPhase::Open, Rect::new(1.0, 2.0, 2.0, 20.0), fields);
        assert_eq!(s.selection, TextRange { start: 2, end: 2 });
        assert_eq!(
            (s.value.as_str(), s.keyboard_type.as_str(), s.input_type),
            ("ağb", "email", TextInputType::Line)
        );
        assert_eq!(s.preedit, None);
        let layout = Layout::of(&i);
        i.text_event(&TextEvent::Compose { text: "çé".into(), cursor: 1 }, 0.0, &U, &layout);
        let s = i.session(TextInputPhase::Update, Rect::default(), fields);
        assert_eq!(s.value, "ağçéb");
        assert_eq!(s.preedit, Some(TextRange { start: 2, end: 4 }));
        assert_eq!(s.selection, TextRange { start: 3, end: 3 });
        assert!(s.editable && !s.readonly && !s.secure);
    }

    #[test]
    fn grapheme_selection_readouts() {
        let mut i = line("ae\u{301}bc");
        assert_eq!(i.caret_position(&U), 4);
        i.set_selection_graphemes(&U, TextRange { start: 9, end: 1 });
        assert_eq!(i.selection(), (1, 6));
        assert_eq!(i.selection_graphemes(&U), TextRange { start: 1, end: 4 });
        i.set_selection_graphemes(&U, TextRange { start: 2, end: 2 });
        assert_eq!(i.selection(), (4, 4));
    }

    #[test]
    fn caret_blinks_after_each_move() {
        let mut i = line("ab");
        plain(&mut i, "ArrowLeft");
        key(&mut i, "ArrowLeft", NONE, 1000.0);
        assert!(i.caret_visible(1400.0, None));
        assert!(!i.caret_visible(1600.0, None));
        assert!(i.caret_visible(2000.0, None));
        assert_eq!(i.caret_next_toggle(1600.0, None), Some(2000.0));
        assert!(i.caret_visible(1600.0, Some(0.0)));
        assert_eq!(i.caret_next_toggle(1600.0, Some(0.0)), None);
        assert!(!i.caret_visible(1250.0, Some(200.0)));
        i.focus_lost(3000.0, &U);
        assert_eq!(i.caret_next_toggle(3000.0, None), None);
    }

    /// A layout that answers arbitrary offsets, as a buggy one might.
    struct Wild {
        seed: usize,
    }

    impl TextLayoutQuery for Wild {
        fn caret_rect(&self, offset: usize) -> Rect {
            Rect::new(offset as f32, -3.0, f32::NAN, 1.0)
        }
        fn line_count(&self) -> usize {
            0
        }
        fn line_of(&self, _: usize) -> usize {
            self.seed
        }
        fn line_bounds(&self, _: usize) -> (usize, usize) {
            (self.seed.wrapping_mul(7), self.seed / 3)
        }
        fn offset_on_line(&self, _: usize, _: f32) -> usize {
            self.seed.wrapping_mul(31)
        }
        fn offset_at_point(&self, _: Point) -> usize {
            self.seed.wrapping_mul(13) % 97
        }
        fn viewport_height(&self) -> f32 {
            f32::INFINITY
        }
    }

    #[test]
    fn random_operations_never_panic() {
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = move || {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            (z ^ (z >> 31)) as usize
        };
        let keys = [
            "ArrowLeft",
            "ArrowRight",
            "ArrowUp",
            "ArrowDown",
            "Home",
            "End",
            "PageUp",
            "PageDown",
            "Backspace",
            "Delete",
            "Enter",
            "a",
            "z",
            "y",
            "é",
            "Space",
        ];
        let texts = ["", "a", "é", "e\u{301}", "\r\n", "日本", "🙂", "x\ny"];
        for round in 0..200 {
            let kind = if round % 2 == 0 { InputKind::Line } else { InputKind::Multiline };
            let os = if round % 3 == 0 { Os::Macos } else { Os::Windows };
            let mut i = input("ağ\u{301}🙂 b\nc", kind, os);
            if round % 5 == 0 {
                i.set_config(
                    InputConfig { max_length: Some(4), case: Some(Case::Upper), ..*i.config() },
                    0.0,
                    &U,
                );
            }
            for step in 0..60 {
                let t = f64::from(step) * 7.0;
                let wild = Wild { seed: next() };
                let n = next();
                let text = texts[n % texts.len()];
                let range = TextRange { start: (next() % 20) as u32, end: (next() % 20) as u32 };
                match n % 9 {
                    0 => {
                        let m = mods(n & 16 != 0, n & 32 != 0, n & 64 != 0, n & 128 != 0);
                        let mut k = press(keys[next() % keys.len()], m);
                        k.repeat = n & 256 != 0;
                        let layout = Layout::of(&i);
                        i.key(&k, t, &U, &layout);
                        i.key(&k, t, &U, &wild);
                    }
                    1 => {
                        let event = match next() % 7 {
                            0 => TextEvent::Insert { text: text.into() },
                            1 => TextEvent::Compose { text: text.into(), cursor: (next() % 9) as u32 },
                            2 => TextEvent::ComposeEnd { text: text.into() },
                            3 => TextEvent::ComposeCancel,
                            4 => TextEvent::Replace { range, text: text.into() },
                            5 => TextEvent::Select { range },
                            _ => TextEvent::Delete {
                                direction: DeleteDirection::Forward,
                                unit: DeleteUnit::Line,
                            },
                        };
                        i.text_event(&event, t, &U, &wild);
                    }
                    2 => {
                        let command =
                            [ClipboardCommand::Copy, ClipboardCommand::Cut, ClipboardCommand::Paste][n % 3];
                        i.clipboard(command, Some(text), t, &U);
                    }
                    3 => {
                        i.pointer_press(
                            Point { x: 1.0, y: 1.0 },
                            (next() % 5) as u32,
                            n & 1 == 0,
                            t,
                            &U,
                            &wild,
                        );
                        i.pointer_drag(Point { x: 0.0, y: 0.0 }, t, &U, &wild);
                    }
                    4 => {
                        i.set_selection_graphemes(&U, range);
                    }
                    5 => {
                        i.set_value_external(text, n & 1 == 0, t, &U);
                    }
                    6 => {
                        i.focus_lost(t, &U);
                        i.focus_gained(t, n & 1 == 0);
                    }
                    7 => {
                        let fields = SessionFields { keyboard_type: "default", autocomplete: None };
                        let s = i.session(TextInputPhase::Update, Rect::default(), fields);
                        assert!(s.selection.start <= s.selection.end);
                    }
                    _ => {
                        i.select_all(t);
                    }
                }
                let (a, f) = i.selection();
                assert!(i.value().is_char_boundary(a) && i.value().is_char_boundary(f));
                assert!(i.selection_graphemes(&U).start <= i.selection_graphemes(&U).end);
            }
        }
    }
}
