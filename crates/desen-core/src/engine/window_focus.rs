//! One window owns focus; native scopes retain their own focus memories.

use std::cell::RefCell;
use std::rc::Rc;

use super::program::TaskKind;
use super::scene::ThingId;
use crate::interaction::focus::{FocusTarget, TaskModality};
use crate::runtime::library_live::SourceOwner;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub scope: Rc<[SourceOwner]>,
    pub target: FocusTarget<ThingId>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Cause {
    pub time: f64,
    pub kind: Option<TaskKind>,
    pub modality: TaskModality,
}

#[derive(Clone, Debug)]
pub(crate) struct Change {
    pub old: Option<Target>,
    pub new: Option<Target>,
    pub cause: Cause,
}

struct SemanticLedger(Rc<dyn Fn(usize, usize)>);
impl std::fmt::Debug for SemanticLedger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SemanticLedger")
    }
}

#[derive(Default, Debug)]
struct Window {
    focused: Option<Target>,
    semantic_ledger: Option<SemanticLedger>,
    assistive: Option<Target>,
    assistive_changes: Vec<(Option<Target>, Option<Target>, f64)>,
    changes: Vec<Change>,
    keys: crate::interaction::keys::KeyTracker<Target>,
    session: Option<Session>,
    shown_session: Option<Session>,
    tab: Option<TabPlan>,
    /// At most one ordinary text selection across the real opaque source scopes.
    text_selection_scope: Option<Rc<[SourceOwner]>>,
    text_selection_lease: u64,
    /// Committed task order is shared by all native scopes of this window.
    announcements: Vec<(Rc<[SourceOwner]>, desen_frame::Announcement)>,
}

#[derive(Clone, Debug)]
pub(crate) struct Context {
    window: Rc<RefCell<Window>>,
    scope: Rc<[SourceOwner]>,
    enabled: bool,
}

impl Default for Context {
    fn default() -> Self {
        Self { window: Default::default(), scope: Default::default(), enabled: true }
    }
}

impl Context {
    pub(crate) fn needs_semantic_ledger(&self) -> bool {
        self.is_root() && self.window.borrow().semantic_ledger.is_none()
    }
    pub(crate) fn semantic_ledger(&self, ledger: Rc<dyn Fn(usize, usize)>) {
        if !self.is_root() {
            return;
        }
        self.window.borrow_mut().semantic_ledger = Some(SemanticLedger(ledger));
        self.fit_semantic_journal();
    }
    fn fit_semantic_journal(&self) {
        use crate::base::{bytes::Count, hash::WordSet};
        let window = self.window.borrow();
        let Some(ledger) = &window.semantic_ledger else { return };
        let bytes = [Count::Least, Count::Most].map(|count| {
            // The real shared Window allocation also contains the inline AT
            // identity/queue headers; dynamic semantic owners are counted below.
            2 * std::mem::size_of::<usize>()
                + std::mem::size_of::<std::cell::RefCell<Window>>()
                + semantic_payload_bytes(&window, count, &mut WordSet::default())
        });
        (ledger.0)(bytes[0], bytes[1]);
    }
    pub(crate) fn announce(&self, notices: Vec<desen_frame::Announcement>) {
        if notices.is_empty() {
            return;
        }
        self.window.borrow_mut().announcements.extend(notices.into_iter().map(|n| (self.scope.clone(), n)));
        self.fit_semantic_journal();
    }
    pub(crate) fn take_announcements(&self) -> Vec<(Rc<[SourceOwner]>, desen_frame::Announcement)> {
        let notices = if self.is_root() {
            std::mem::take(&mut self.window.borrow_mut().announcements)
        } else {
            Vec::new()
        };
        self.fit_semantic_journal();
        notices
    }
    pub(crate) fn bind_child(&mut self, parent: &Self, owner: SourceOwner, enabled: bool) -> bool {
        let same = Rc::ptr_eq(&self.window, &parent.window)
            && self.scope.len() == parent.scope.len() + 1
            && self.scope.starts_with(&parent.scope)
            && self.scope.last() == Some(&owner);
        if !same {
            let mut scope = parent.scope.to_vec();
            scope.push(owner);
            self.window = parent.window.clone();
            self.scope = scope.into();
        }
        let enabled = parent.enabled && enabled;
        let changed = !same || self.enabled != enabled;
        self.enabled = enabled;
        changed
    }

    pub(crate) fn assistive(&self) -> Option<ThingId> {
        self.window.borrow().assistive.as_ref().filter(|t| t.scope == self.scope).map(|t| t.target.thing())
    }
    pub(crate) fn set_assistive(&self, target: Option<ThingId>, time: f64) {
        let mut window = self.window.borrow_mut();
        if target.is_none()
            && !self.is_root()
            && window.assistive.as_ref().is_none_or(|t| t.scope != self.scope)
        {
            return;
        }
        let next =
            target.map(|target| Target { scope: self.scope.clone(), target: FocusTarget::Thing(target) });
        if window.assistive == next {
            return;
        }
        let old = std::mem::replace(&mut window.assistive, next.clone());
        window.assistive_changes.push((old, next, time));
        drop(window);
        self.fit_semantic_journal();
    }
    pub(crate) fn take_assistive_changes(&self) -> Vec<(Option<Target>, Option<Target>, f64)> {
        let changes = if self.is_root() {
            std::mem::take(&mut self.window.borrow_mut().assistive_changes)
        } else {
            Vec::new()
        };
        self.fit_semantic_journal();
        changes
    }

    pub(crate) fn text_selection_revision(&self) -> u64 {
        self.window.borrow().text_selection_lease
    }

    pub(crate) fn claim_text_selection(&self) -> u64 {
        let mut window = self.window.borrow_mut();
        if window.text_selection_scope.as_deref() != Some(self.scope.as_ref()) {
            window.text_selection_lease = window.text_selection_lease.wrapping_add(1);
            window.text_selection_scope = Some(self.scope.clone());
        }
        window.text_selection_lease
    }

    pub(crate) fn owns_text_selection(&self, lease: u64) -> bool {
        let window = self.window.borrow();
        window.text_selection_lease == lease
            && window.text_selection_scope.as_deref() == Some(self.scope.as_ref())
    }

    /// Genuine outside presses and real text-input focus clear the one lease.
    pub(crate) fn clear_text_selection(&self) {
        let mut window = self.window.borrow_mut();
        if window.text_selection_scope.take().is_some() {
            window.text_selection_lease = window.text_selection_lease.wrapping_add(1);
        }
    }

    pub(crate) fn enabled(&self) -> bool {
        self.enabled
    }

    pub(crate) fn is_root(&self) -> bool {
        self.scope.is_empty()
    }

    pub(crate) fn focused(&self) -> Option<FocusTarget<ThingId>> {
        self.window
            .borrow()
            .focused
            .as_ref()
            .filter(|target| target.scope == self.scope)
            .map(|target| target.target)
    }

    pub(crate) fn descendant(&self) -> Option<SourceOwner> {
        let window = self.window.borrow();
        let target = window.focused.as_ref()?;
        target.scope.starts_with(&self.scope).then(|| target.scope.get(self.scope.len()).copied()).flatten()
    }

    pub(crate) fn foreign_scope(&self) -> Option<Vec<SourceOwner>> {
        let window = self.window.borrow();
        let target = window.focused.as_ref()?;
        (target.scope.starts_with(&self.scope) && target.scope.len() > self.scope.len())
            .then(|| target.scope[self.scope.len()..].to_vec())
    }

    pub(crate) fn set(&self, target: Option<FocusTarget<ThingId>>, cause: Cause) {
        let mut window = self.window.borrow_mut();
        // Clearing an inactive scope never clears another scope's focus.
        if target.is_none() && window.focused.as_ref().is_none_or(|focused| focused.scope != self.scope) {
            return;
        }
        let new = target.map(|target| Target { scope: self.scope.clone(), target });
        if window.focused == new {
            return;
        }
        let old = std::mem::replace(&mut window.focused, new.clone());
        if window.session.as_ref().is_some_and(|session| Some(&session.owner) != new.as_ref()) {
            window.session = None;
        }
        window.changes.push(Change { old, new, cause });
    }

    pub(crate) fn retire(&self, owner: SourceOwner, cause: Cause) {
        let mut window = self.window.borrow_mut();
        window.announcements.retain(|(scope, _)| {
            !(scope.starts_with(&self.scope) && scope.get(self.scope.len()) == Some(&owner))
        });
        if window.assistive.as_ref().is_some_and(|target| {
            target.scope.starts_with(&self.scope) && target.scope.get(self.scope.len()) == Some(&owner)
        }) {
            let old = window.assistive.take();
            window.assistive_changes.push((old, None, cause.time));
        }
        let selection_retires = window.text_selection_scope.as_ref().is_some_and(|scope| {
            scope.starts_with(&self.scope) && scope.get(self.scope.len()) == Some(&owner)
        });
        if selection_retires {
            window.text_selection_scope = None;
            window.text_selection_lease = window.text_selection_lease.wrapping_add(1);
        }
        let retire = window.focused.as_ref().is_some_and(|target| {
            target.scope.starts_with(&self.scope) && target.scope.get(self.scope.len()) == Some(&owner)
        });
        if retire {
            let old = window.focused.take();
            window.session = None;
            window.changes.push(Change { old, new: None, cause });
        }
        drop(window);
        self.fit_semantic_journal();
    }

    pub(crate) fn take_changes(&self) -> Vec<Change> {
        if self.is_root() { std::mem::take(&mut self.window.borrow_mut().changes) } else { Vec::new() }
    }
}

impl Context {
    pub(crate) fn key_target(&self, input: &desen_frame::KeyInput) -> Option<Target> {
        let window = self.window.borrow();
        match input.kind {
            desen_frame::KeyPhase::Down => window.focused.clone(),
            desen_frame::KeyPhase::Up => window.keys.press_target(&input.key).cloned(),
        }
    }

    pub(crate) fn focus_target(&self) -> Option<Target> {
        self.window.borrow().focused.clone()
    }

    pub(crate) fn relative_scope<'a>(&self, target: &'a Target) -> Option<&'a [SourceOwner]> {
        target.scope.starts_with(&self.scope).then(|| &target.scope[self.scope.len()..])
    }

    pub(crate) fn route_to(&self, target: &Target) -> Option<SourceOwner> {
        target.scope.starts_with(&self.scope).then(|| target.scope.get(self.scope.len()).copied()).flatten()
    }

    pub(crate) fn key_down(&self, input: &desen_frame::KeyInput, target: Option<ThingId>) {
        let target =
            target.map(|thing| Target { scope: self.scope.clone(), target: FocusTarget::Thing(thing) });
        self.window.borrow_mut().keys.key_down(input, target);
    }

    /// A foreign old target means a genuine press existed; the current
    /// native scope applies its ordinary unavailable-target fallback.
    pub(crate) fn key_up(&self, input: &desen_frame::KeyInput) -> Option<Option<ThingId>> {
        self.window
            .borrow_mut()
            .keys
            .key_up(input)
            .map(|target| (target.scope == self.scope).then(|| target.target.thing()))
    }

    pub(crate) fn set_modifiers(&self, modifiers: desen_frame::Modifiers) {
        self.window.borrow_mut().keys.set_modifiers(modifiers);
    }

    pub(crate) fn modifiers(&self) -> desen_frame::Modifiers {
        self.window.borrow().keys.modifiers()
    }

    pub(crate) fn is_held(&self, name: &str) -> bool {
        self.window.borrow().keys.is_held(name)
    }

    pub(crate) fn window_blur(&self) {
        // The physical window observes this once. Descendant environment
        // tasks can arrive later without cancelling newer physical presses.
        if self.is_root() {
            self.window.borrow_mut().keys.window_blur();
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Session {
    pub owner: Target,
    pub value: desen_frame::TextInputSession,
}

impl Context {
    pub(crate) fn offer_session(&self, current: Option<(ThingId, desen_frame::TextInputSession)>) {
        let mut window = self.window.borrow_mut();
        let current = current.and_then(|(thing, value)| {
            window
                .focused
                .as_ref()
                .filter(|target| target.scope == self.scope && target.target.thing() == thing)
                .cloned()
                .map(|owner| Session { owner, value })
        });
        if let Some(current) = current {
            if window.text_selection_scope.take().is_some() {
                window.text_selection_lease = window.text_selection_lease.wrapping_add(1);
            }
            window.session = Some(current);
        } else if window.session.as_ref().is_some_and(|session| session.owner.scope == self.scope) {
            window.session = None;
        }
    }

    pub(crate) fn take_session(&self) -> Option<Session> {
        self.window.borrow_mut().session.take()
    }

    pub(crate) fn session_requests(&self, current: Option<Session>) -> Vec<desen_frame::Request> {
        use desen_frame::{Request, TextInputPhase};
        let mut window = self.window.borrow_mut();
        let current = current.filter(|session| window.focused.as_ref() == Some(&session.owner));
        let old = window.shown_session.take();
        let request = |session: &Session, phase| {
            Request::TextInput(desen_frame::TextInputSession { phase, ..session.value.clone() })
        };
        let mut requests = Vec::new();
        match (&old, &current) {
            (None, None) => {}
            (Some(old), None) => requests.push(request(old, TextInputPhase::Close)),
            (None, Some(current)) => requests.push(request(current, TextInputPhase::Open)),
            (Some(old), Some(current)) if old.owner != current.owner => {
                requests.push(request(old, TextInputPhase::Close));
                requests.push(request(current, TextInputPhase::Open));
            }
            (Some(old), Some(current)) if old.value != current.value => {
                requests.push(request(current, TextInputPhase::Update))
            }
            _ => {}
        }
        window.shown_session = current;
        requests
    }
}

#[derive(Debug)]
struct TabPlan {
    direction: crate::interaction::keys::TabDirection,
    target: Option<Target>,
    applied: bool,
}

pub(crate) struct TabInput {
    window: Rc<RefCell<Window>>,
}
impl Drop for TabInput {
    fn drop(&mut self) {
        self.window.borrow_mut().tab = None;
    }
}

impl Context {
    pub(crate) fn scope(&self) -> &[SourceOwner] {
        &self.scope
    }
    pub(crate) fn scoped(&self, target: FocusTarget<ThingId>) -> Target {
        Target { scope: self.scope.clone(), target }
    }

    pub(crate) fn begin_tab(
        &self,
        plan: Option<(crate::interaction::keys::TabDirection, Option<Target>)>,
    ) -> Option<TabInput> {
        if !self.is_root() {
            return None;
        }
        self.window.borrow_mut().tab =
            plan.map(|(direction, target)| TabPlan { direction, target, applied: false });
        self.window.borrow().tab.as_ref().map(|_| TabInput { window: self.window.clone() })
    }

    pub(crate) fn tab_target(
        &self,
        direction: crate::interaction::keys::TabDirection,
    ) -> Option<Option<Target>> {
        let mut window = self.window.borrow_mut();
        let plan = window.tab.as_mut().filter(|plan| plan.direction == direction)?;
        if plan.applied {
            return Some(None);
        }
        plan.applied = true;
        Some(plan.target.clone())
    }

    pub(crate) fn move_to(&self, target: Target, cause: Cause) {
        let mut window = self.window.borrow_mut();
        if window.focused.as_ref() == Some(&target) {
            return;
        }
        let new = Some(target);
        let old = std::mem::replace(&mut window.focused, new.clone());
        window.session = None;
        window.changes.push(Change { old, new, cause });
    }
}

fn semantic_payload_bytes(
    window: &Window,
    count: crate::base::bytes::Count,
    seen: &mut crate::base::hash::WordSet<usize>,
) -> usize {
    use std::mem::size_of;
    let mut bytes = window.announcements.capacity()
        * size_of::<(Rc<[SourceOwner]>, desen_frame::Announcement)>()
        + window.announcements.iter().map(|(_, n)| n.text.capacity()).sum::<usize>()
        + window.assistive_changes.capacity() * size_of::<(Option<Target>, Option<Target>, f64)>();
    let mut scope = |scope: &Rc<[SourceOwner]>| {
        bytes += count
            .shared(
                scope.as_ptr() as usize,
                Rc::strong_count(scope),
                2 * size_of::<usize>() + size_of_val(scope.as_ref()),
                seen,
            )
            .unwrap_or(0);
    };
    for (path, _) in &window.announcements {
        scope(path);
    }
    if let Some(target) = &window.assistive {
        scope(&target.scope);
    }
    for (old, new, _) in &window.assistive_changes {
        for t in [old, new].into_iter().flatten() {
            scope(&t.scope);
        }
    }
    bytes
}
impl Context {
    #[cfg(test)]
    pub(crate) fn semantic_payload_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        if self.is_root() { semantic_payload_bytes(&self.window.borrow(), count, seen) } else { 0 }
    }
}

#[cfg(test)]
pub(crate) fn oracle_target(t: &Target) -> crate::runtime::OracleValue {
    use crate::runtime::oracle::{record, uint};
    record([
        ("scope", oracle_scope(&t.scope)),
        ("target", crate::interaction::focus::oracle_target(t.target, &mut |id| uint(id))),
    ])
}
#[cfg(test)]
fn oracle_scope(scope: &[SourceOwner]) -> crate::runtime::OracleValue {
    use crate::runtime::oracle::{record, sequence, uint};
    sequence(
        scope.iter().map(|o| record([("logical-mount", uint(o.thing)), ("generation", uint(o.generation))])),
    )
}
#[cfg(test)]
impl Context {
    pub(crate) fn oracle_same_window(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.window, &other.window)
    }
    pub(crate) fn oracle_snapshot(&self) -> crate::runtime::OracleValue {
        use crate::engine::oracle::{frame_rect, tag};
        use crate::runtime::oracle::{boolean, optional, real, record, sequence, text, uint};
        fn session(s: &Session) -> crate::runtime::OracleValue {
            let v = &s.value;
            record([
                ("owner", oracle_target(&s.owner)),
                ("target", optional(v.target.as_deref(), text)),
                ("phase", tag(v.phase)),
                ("caret", frame_rect(v.caret)),
                ("value", text(&v.value)),
                (
                    "selection",
                    record([
                        ("start", uint(u64::from(v.selection.start))),
                        ("end", uint(u64::from(v.selection.end))),
                    ]),
                ),
                (
                    "preedit",
                    optional(v.preedit, |r| {
                        record([("start", uint(u64::from(r.start))), ("end", uint(u64::from(r.end)))])
                    }),
                ),
                ("input-type", tag(v.input_type)),
                ("keyboard-type", text(&v.keyboard_type)),
                ("autocomplete", optional(v.autocomplete.as_deref(), text)),
                ("secure", boolean(v.secure)),
                ("readonly", boolean(v.readonly)),
                ("editable", boolean(v.editable)),
                ("reset", boolean(v.reset)),
            ])
        }
        let w = self.window.borrow();
        record([
            ("scope", oracle_scope(&self.scope)),
            ("enabled", boolean(self.enabled)),
            ("focused", optional(w.focused.as_ref(), oracle_target)),
            ("assistive", optional(w.assistive.as_ref(), oracle_target)),
            (
                "assistive-changes",
                sequence(w.assistive_changes.iter().map(|(old, new, t)| {
                    record([
                        ("old", optional(old.as_ref(), oracle_target)),
                        ("new", optional(new.as_ref(), oracle_target)),
                        ("time", real(*t)),
                    ])
                })),
            ),
            (
                "changes",
                sequence(w.changes.iter().map(|c| {
                    record([
                        ("old", optional(c.old.as_ref(), oracle_target)),
                        ("new", optional(c.new.as_ref(), oracle_target)),
                        ("time", real(c.cause.time)),
                        ("kind", optional(c.cause.kind, tag)),
                        ("modality", tag(c.cause.modality)),
                    ])
                })),
            ),
            ("keys", w.keys.oracle_snapshot(&mut oracle_target)),
            ("session", optional(w.session.as_ref(), session)),
            ("shown-session", optional(w.shown_session.as_ref(), session)),
            (
                "tab",
                optional(w.tab.as_ref(), |t| {
                    record([
                        ("direction", tag(t.direction)),
                        ("target", optional(t.target.as_ref(), oracle_target)),
                        ("applied", boolean(t.applied)),
                    ])
                }),
            ),
            ("text-selection-scope", optional(w.text_selection_scope.as_ref(), |s| oracle_scope(s))),
            ("text-selection-lease", uint(w.text_selection_lease)),
            (
                "announcements",
                sequence(w.announcements.iter().map(|(scope, n)| {
                    record([
                        ("scope", oracle_scope(scope)),
                        ("text", text(&n.text)),
                        ("politeness", tag(n.politeness)),
                    ])
                })),
            ),
        ])
        // semantic_ledger is an accounting callback, not authored/future
        // behavior. It is neither called nor serialized by this observer.
    }
}
