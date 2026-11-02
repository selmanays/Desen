//! Keyboard focus (spec 06 §7): Tab order and stops (§7.9), focus scopes
//! and their arrow navigation (§7.10), request resolution (§7.3), press
//! focus (§7.4), loss and restore (§7.5), modality and `focus-visible`
//! (§7.7).
//!
//! `Focus` holds the focus and the per-scope memory the rules need; the
//! runtime applies every move through `Focus::set` and reads the tree
//! through `FocusTree`. The layout that applies a move reveals the focused
//! thing (`layout::Layout::reveal`).

use desen_frame::{KeyInput, KeyPhase, Rect};

use super::keys::TabDirection;

/// `interaction.focus.focus-scope.navigation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Navigation {
    HorizontalArrows,
    VerticalArrows,
    Arrows,
    Grid,
}

/// `interaction.focus.focus-scope.entry`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Entry {
    First,
    Last,
    Selected,
    LastFocused,
}

/// `interaction.focus.focus-scope.restore`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Restore<I> {
    Previous,
    Thing(I),
    Skip,
}

/// A focus scope's configuration (06 §7.10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FocusScope<I> {
    pub trap: bool,
    pub navigation: Option<Navigation>,
    pub wrap: bool,
    pub typeahead: bool,
    pub entry: Entry,
    pub restore: Restore<I>,
}

/// What the focus rules ask about the mounted tree.
pub trait FocusTree {
    type Id: Copy + PartialEq;
    /// The top layer's root: Tab never leaves it (06 §7.6 item 2).
    fn root(&self) -> Self::Id;
    /// The logical parent (template and slot boundaries crossed).
    fn parent(&self, id: Self::Id) -> Option<Self::Id>;
    /// The logical children, in child order.
    fn child_count(&self, id: Self::Id) -> usize;
    fn child(&self, id: Self::Id, index: usize) -> Option<Self::Id>;
    /// The resolved `interaction.focus.focusable`, false for everything
    /// 06 §7.1 item 3 excludes.
    fn focusable(&self, id: Self::Id) -> bool;
    /// `interaction.focus.focus-order`.
    fn focus_order(&self, id: Self::Id) -> f64;
    /// The thing's focus scope when it is one (06 §7.10 item 1). An
    /// overlay layer's root reports `trap: true`, `entry: first` and
    /// `restore: previous` unless its own leaves say otherwise (§7.6).
    fn scope(&self, id: Self::Id) -> Option<FocusScope<Self::Id>>;
    /// The link stops of the thing's shown text (06 §7.9 item 2).
    fn link_stops(&self, id: Self::Id) -> u32;
    /// `manipulation.selected`.
    fn selected(&self, id: Self::Id) -> bool;
    /// Painted bounds in viewport space, for `grid` navigation.
    fn bounds(&self, id: Self::Id) -> Rect;
    /// The effective `layout.direction` is `rtl`.
    fn rtl(&self, id: Self::Id) -> bool;
}

/// The logical facts Tab needs. A composed native tree need not invent
/// geometry to provide traversal, links and scope entry.
pub trait TabTree {
    type Id: Copy + PartialEq;
    fn tab_root(&self) -> Self::Id;
    fn tab_parent(&self, id: Self::Id) -> Option<Self::Id>;
    fn tab_child_count(&self, id: Self::Id) -> usize;
    fn tab_child(&self, id: Self::Id, index: usize) -> Option<Self::Id>;
    fn tab_focusable(&self, id: Self::Id) -> bool;
    fn tab_order(&self, id: Self::Id) -> f64;
    fn tab_scope(&self, id: Self::Id) -> Option<FocusScope<Self::Id>>;
    fn tab_links(&self, id: Self::Id) -> u32;
    fn tab_selected(&self, id: Self::Id) -> bool;
    fn tab_remembered(&self, _scope: Self::Id, _members: &[Self::Id]) -> Option<Self::Id> {
        None
    }
}

impl<T: FocusTree> TabTree for T {
    type Id = <T as FocusTree>::Id;
    fn tab_root(&self) -> <T as FocusTree>::Id {
        self.root()
    }
    fn tab_parent(&self, id: <T as FocusTree>::Id) -> Option<<T as FocusTree>::Id> {
        self.parent(id)
    }
    fn tab_child_count(&self, id: <T as FocusTree>::Id) -> usize {
        self.child_count(id)
    }
    fn tab_child(&self, id: <T as FocusTree>::Id, index: usize) -> Option<<T as FocusTree>::Id> {
        self.child(id, index)
    }
    fn tab_focusable(&self, id: <T as FocusTree>::Id) -> bool {
        self.focusable(id)
    }
    fn tab_order(&self, id: <T as FocusTree>::Id) -> f64 {
        self.focus_order(id)
    }
    fn tab_scope(&self, id: <T as FocusTree>::Id) -> Option<FocusScope<<T as FocusTree>::Id>> {
        self.scope(id)
    }
    fn tab_links(&self, id: <T as FocusTree>::Id) -> u32 {
        self.link_stops(id)
    }
    fn tab_selected(&self, id: <T as FocusTree>::Id) -> bool {
        self.selected(id)
    }
}

fn tab_contains<T: TabTree>(tree: &T, ancestor: T::Id, id: T::Id) -> bool {
    let mut at = Some(id);
    while let Some(id) = at {
        if id == ancestor {
            return true;
        }
        at = tree.tab_parent(id);
    }
    false
}

/// What holds focus: a thing, or one of its link runs (06 §7.9 item 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FocusTarget<I> {
    Thing(I),
    /// The thing and the index of the link stop among its link runs.
    Link(I, u32),
}

impl<I: Copy> FocusTarget<I> {
    /// The thing that is `interaction.focus.focused`.
    pub fn thing(self) -> I {
        match self {
            FocusTarget::Thing(id) | FocusTarget::Link(id, _) => id,
        }
    }
}

/// The modality of the task that moves focus (06 §7.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TaskModality {
    Pointer,
    Touch,
    Keyboard,
    Assistive,
}

/// A scope that closed (unmounted, hid or began exiting) while focus was
/// inside it, or while nothing was focused and it held the last focus
/// (06 §7.5 item 1). The runtime decides "inside" before unmounting,
/// for example with `contains`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClosedScope<I> {
    pub scope: I,
    pub restore: Restore<I>,
}

/// A focus-scope navigation key (06 §7.10 item 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavKey {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
}

/// The navigation key a press is: arrows, Home and End. Alt belongs to
/// the reorder keys, which come earlier in the chain.
pub fn nav_key(input: &KeyInput) -> Option<NavKey> {
    if input.kind != KeyPhase::Down || input.modifiers.alt {
        return None;
    }
    match input.key.as_str() {
        "ArrowUp" => Some(NavKey::Up),
        "ArrowDown" => Some(NavKey::Down),
        "ArrowLeft" => Some(NavKey::Left),
        "ArrowRight" => Some(NavKey::Right),
        "Home" => Some(NavKey::Home),
        "End" => Some(NavKey::End),
        _ => None,
    }
}

/// The result of a navigation key a scope used: `target` is the member to
/// focus, `None` when focus cannot move. The key is consumed either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NavOutcome<I> {
    pub scope: I,
    pub target: Option<I>,
}

/// Whether `ancestor` is `id` or one of its ancestors.
pub fn contains<T: FocusTree>(tree: &T, ancestor: T::Id, id: T::Id) -> bool {
    let mut at = Some(id);
    while let Some(x) = at {
        if x == ancestor {
            return true;
        }
        at = tree.parent(x);
    }
    false
}

/// The innermost focusable ancestor-or-self of a press's dispatch target
/// (06 §7.4); `None` clears focus. A press never focuses a link run.
pub fn press_focus<T: FocusTree>(tree: &T, target: T::Id) -> Option<T::Id> {
    let mut at = Some(target);
    while let Some(id) = at {
        if tree.focusable(id) {
            return Some(id);
        }
        at = tree.parent(id);
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Stop<I> {
    Thing(I),
    Link(I, u32),
    /// A roving scope and the member entering it focuses.
    Roving(I, I),
}

/// Depth-first traversal in Tab order: children by ascending
/// `focus-order`, ties in child order (06 §7.9 item 1).
struct Walk<I> {
    stack: Vec<I>,
    kids: Vec<(f64, usize, I)>,
}

impl<I: Copy> Walk<I> {
    fn new(start: I) -> Self {
        Walk { stack: vec![start], kids: Vec::new() }
    }

    fn next(&mut self) -> Option<I> {
        self.stack.pop()
    }

    fn descend<T: TabTree<Id = I>>(&mut self, tree: &T, id: I) {
        self.kids.clear();
        for index in 0..tree.tab_child_count(id) {
            if let Some(child) = tree.tab_child(id, index) {
                self.kids.push((tree.tab_order(child), index, child));
            }
        }
        self.kids.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        self.stack.extend(self.kids.iter().rev().map(|kid| kid.2));
    }
}

/// Keyboard focus and the memory its rules need.
#[derive(Debug, Clone, PartialEq)]
pub struct Focus<I> {
    focused: Option<FocusTarget<I>>,
    /// The thing that last received focus.
    last_holder: Option<I>,
    /// Per scope: the thing focused just before focus last entered it from
    /// outside (`restore: previous`).
    previous: Vec<(I, Option<I>)>,
    /// Per scope: the member that last received focus (`entry:
    /// last-focused`).
    last_focused: Vec<(I, I)>,
    moved_by_keyboard: bool,
    keyboard_since_move: bool,
}

impl<I: Copy + PartialEq> Default for Focus<I> {
    fn default() -> Self {
        Focus {
            focused: None,
            last_holder: None,
            previous: Vec::new(),
            last_focused: Vec::new(),
            moved_by_keyboard: false,
            keyboard_since_move: false,
        }
    }
}

impl<I: Copy + PartialEq> Focus<I> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn focused(&self) -> Option<FocusTarget<I>> {
        self.focused
    }

    /// The `interaction.focus.focused` thing.
    pub fn focused_thing(&self) -> Option<I> {
        self.focused.map(FocusTarget::thing)
    }

    /// The thing that last received focus, even if focus is gone now.
    pub fn last_holder(&self) -> Option<I> {
        self.last_holder
    }

    /// Applies a focus move made in a task of `modality`, updating the
    /// scope memory. The runtime then reveals the new target unless the
    /// move is a press's built-in focus (06 §7.8 item 1).
    pub fn set<T: FocusTree<Id = I>>(
        &mut self,
        tree: &T,
        target: Option<FocusTarget<I>>,
        modality: TaskModality,
    ) {
        let old = self.focused_thing();
        self.focused = target;
        self.moved_by_keyboard = modality == TaskModality::Keyboard;
        self.keyboard_since_move = false;
        let Some(new) = target.map(FocusTarget::thing) else { return };
        self.last_holder = Some(new);
        let mut at = Some(new);
        let mut nearest = true;
        while let Some(id) = at {
            if tree.scope(id).is_some() {
                if id != new && nearest && tree.focusable(new) {
                    upsert(&mut self.last_focused, id, new);
                    nearest = false;
                }
                if old.is_none_or(|old| !contains(tree, id, old)) {
                    upsert(&mut self.previous, id, old);
                }
            }
            at = tree.parent(id);
        }
    }

    /// `responsive.input.modality` was set before an input's dispatch.
    pub fn modality_changed(&mut self, keyboard: bool) {
        if keyboard {
            self.keyboard_since_move = true;
        }
    }

    /// `interaction.focus.focus-visible` of the focused thing (06 §7.7).
    /// `editable_text_input`: it is a text input with `input.editable`.
    pub fn focus_visible(&self, editable_text_input: bool) -> bool {
        self.focused.is_some() && (self.moved_by_keyboard || self.keyboard_since_move || editable_text_input)
    }

    /// Drops what the focus remembers about an unmounted thing.
    pub fn forget(&mut self, id: I) {
        if self.focused_thing() == Some(id) {
            self.focused = None;
        }
        if self.last_holder == Some(id) {
            self.last_holder = None;
        }
        self.previous.retain(|(scope, _)| *scope != id);
        for (_, thing) in &mut self.previous {
            if *thing == Some(id) {
                *thing = None;
            }
        }
        self.last_focused.retain(|(scope, member)| *scope != id && *member != id);
    }

    /// Tab or shift+Tab (06 §7.9): the next stop in the top layer, or in
    /// the innermost trap around focus, wrapping. `None` when there are no
    /// stops.
    pub fn tab<T: TabTree<Id = I>>(&self, tree: &T, direction: TabDirection) -> Option<FocusTarget<I>> {
        self.tab_from(tree, self.focused, direction)
    }

    /// Query the same traversal from an actual focus held by a composed tree.
    pub fn tab_from<T: TabTree<Id = I>>(
        &self,
        tree: &T,
        current: Option<FocusTarget<I>>,
        direction: TabDirection,
    ) -> Option<FocusTarget<I>> {
        let focused = current.map(FocusTarget::thing);
        let from = focused.and_then(|f| innermost_trap(tree, f)).unwrap_or_else(|| tree.tab_root());
        let (stops, probe) = self.stops(tree, from, focused);
        let n = stops.len();
        if n == 0 {
            return None;
        }
        let exact = current.and_then(|target| {
            stops.iter().position(|stop| match (*stop, target) {
                (Stop::Thing(a), FocusTarget::Thing(b)) => a == b,
                (Stop::Link(a, i), FocusTarget::Link(b, j)) => a == b && i == j,
                (Stop::Roving(scope, _), target) => tab_contains(tree, scope, target.thing()),
                _ => false,
            })
        });
        let index = match (direction, exact, probe) {
            (TabDirection::Forward, Some(j), _) => (j + 1) % n,
            (TabDirection::Backward, Some(j), _) => (j + n - 1) % n,
            (TabDirection::Forward, None, Some(p)) => p % n,
            (TabDirection::Backward, None, Some(p)) => (p + n - 1) % n,
            (TabDirection::Forward, None, None) => 0,
            (TabDirection::Backward, None, None) => n - 1,
        };
        stops.get(index).map(|stop| match *stop {
            Stop::Thing(id) => FocusTarget::Thing(id),
            Stop::Link(id, run) => FocusTarget::Link(id, run),
            Stop::Roving(_, entry) => FocusTarget::Thing(entry),
        })
    }

    /// The stops of `from`'s subtree in Tab order, and where `probe` sits
    /// among them (the number of stops before it).
    fn stops<T: TabTree<Id = I>>(
        &self,
        tree: &T,
        from: I,
        probe: Option<I>,
    ) -> (Vec<Stop<I>>, Option<usize>) {
        let mut stops = Vec::new();
        let mut position = None;
        let mut walk = Walk::new(from);
        while let Some(id) = walk.next() {
            if probe == Some(id) {
                position = Some(stops.len());
            }
            if id != from
                && let Some(scope) = tree.tab_scope(id)
                && scope.navigation.is_some()
            {
                if let Some(entry) = self.tab_entry_member(tree, id, &scope) {
                    stops.push(Stop::Roving(id, entry));
                }
                continue;
            }
            if tree.tab_focusable(id) {
                stops.push(Stop::Thing(id));
            }
            for run in 0..tree.tab_links(id) {
                stops.push(Stop::Link(id, run));
            }
            walk.descend(tree, id);
        }
        (stops, position)
    }

    /// The members of a scope in Tab order (06 §7.10 item 2): focusable
    /// things whose nearest scope ancestor is the scope. Nested scopes'
    /// insides belong to them.
    pub fn members<T: FocusTree<Id = I>>(tree: &T, scope: I, out: &mut Vec<I>) {
        Self::tab_members(tree, scope, out);
    }

    fn tab_members<T: TabTree<Id = I>>(tree: &T, scope: I, out: &mut Vec<I>) {
        let mut walk = Walk::new(scope);
        while let Some(id) = walk.next() {
            if id != scope {
                if tree.tab_focusable(id) {
                    out.push(id);
                }
                if tree.tab_scope(id).is_some() {
                    continue;
                }
            }
            walk.descend(tree, id);
        }
    }

    /// The member focus goes to when it enters a scope whole (06 §7.10
    /// item 6).
    pub fn entry_member<T: FocusTree<Id = I>>(
        &self,
        tree: &T,
        scope: I,
        config: &FocusScope<I>,
    ) -> Option<I> {
        self.tab_entry_member(tree, scope, config)
    }

    pub fn remembered_member(&self, scope: I) -> Option<I> {
        lookup(&self.last_focused, scope)
    }

    fn tab_entry_member<T: TabTree<Id = I>>(&self, tree: &T, scope: I, config: &FocusScope<I>) -> Option<I> {
        let mut members = Vec::new();
        Self::tab_members(tree, scope, &mut members);
        let chosen = match config.entry {
            Entry::First => None,
            Entry::Last => members.last().copied(),
            Entry::Selected => members.iter().copied().find(|&m| tree.tab_selected(m)),
            Entry::LastFocused => lookup(&self.last_focused, scope)
                .or_else(|| tree.tab_remembered(scope, &members))
                .filter(|remembered| members.contains(remembered)),
        };
        chosen.or_else(|| members.first().copied())
    }

    /// Resolves the target of a request (autofocus, `focus` action,
    /// `focused` change, assistive focus; 06 §7.3). `None`: the request
    /// drops and focus stays.
    pub fn resolve_request<T: FocusTree<Id = I>>(&self, tree: &T, target: I) -> Option<I> {
        if tree.focusable(target) {
            return Some(target);
        }
        if let Some(scope) = tree.scope(target) {
            return self.entry_member(tree, target, &scope);
        }
        let (stops, _) = self.stops(tree, target, None);
        stops.iter().find_map(|stop| match *stop {
            Stop::Thing(id) => Some(id),
            Stop::Roving(_, entry) => Some(entry),
            Stop::Link(..) => None,
        })
    }

    /// Where focus goes when it is lost (06 §7.5 item 3): the restore
    /// target of the outermost scope that closed with focus inside, else
    /// the nearest focusable ancestor of the thing that lost focus
    /// (walking up from `lost_parent`, its nearest still-mounted
    /// ancestor), else nowhere.
    pub fn resolve_loss<T: FocusTree<Id = I>>(
        &self,
        tree: &T,
        outermost_closed: Option<ClosedScope<I>>,
        lost_parent: Option<I>,
    ) -> Option<I> {
        let restored = outermost_closed.and_then(|closed| match closed.restore {
            Restore::Previous => lookup(&self.previous, closed.scope).flatten(),
            Restore::Thing(id) => Some(id),
            Restore::Skip => None,
        });
        if let Some(id) = restored.filter(|&id| tree.focusable(id)) {
            return Some(id);
        }
        lost_parent.and_then(|parent| press_focus(tree, parent))
    }

    /// A navigation key offered to the scopes around focus (06 §7.10 items
    /// 3–4). `None`: no scope used the key.
    pub fn navigate<T: FocusTree<Id = I>>(&self, tree: &T, key: NavKey) -> Option<NavOutcome<I>> {
        let focused = self.focused_thing()?;
        let mut members = Vec::new();
        let mut at = tree.parent(focused);
        while let Some(scope_id) = at {
            if let Some(scope) = tree.scope(scope_id) {
                if let Some(navigation) = scope.navigation
                    && covers(navigation, key)
                {
                    members.clear();
                    Self::members(tree, scope_id, &mut members);
                    let position = position_member(tree, &members, focused);
                    if let Some(position) = position {
                        let target =
                            step(tree, &members, position, key, navigation, &scope, tree.rtl(scope_id));
                        return Some(NavOutcome { scope: scope_id, target });
                    }
                }
                if scope.trap {
                    return None;
                }
            }
            at = tree.parent(scope_id);
        }
        None
    }
}

fn upsert<K: PartialEq, V>(list: &mut Vec<(K, V)>, key: K, value: V) {
    match list.iter_mut().find(|(k, _)| *k == key) {
        Some(entry) => entry.1 = value,
        None => list.push((key, value)),
    }
}

fn lookup<K: PartialEq, V: Copy>(list: &[(K, V)], key: K) -> Option<V> {
    list.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

fn innermost_trap<T: TabTree>(tree: &T, id: T::Id) -> Option<T::Id> {
    let mut at = Some(id);
    while let Some(x) = at {
        if tree.tab_scope(x).is_some_and(|scope| scope.trap) {
            return Some(x);
        }
        at = tree.tab_parent(x);
    }
    None
}

fn covers(navigation: Navigation, key: NavKey) -> bool {
    match key {
        NavKey::Home | NavKey::End => true,
        NavKey::Left | NavKey::Right => navigation != Navigation::VerticalArrows,
        NavKey::Up | NavKey::Down => navigation != Navigation::HorizontalArrows,
    }
}

/// The index of the member that is the focused thing or its ancestor.
fn position_member<T: FocusTree>(tree: &T, members: &[T::Id], focused: T::Id) -> Option<usize> {
    let mut at = Some(focused);
    while let Some(id) = at {
        if let Some(index) = members.iter().position(|&m| m == id) {
            return Some(index);
        }
        at = tree.parent(id);
    }
    None
}

fn step<T: FocusTree>(
    tree: &T,
    members: &[T::Id],
    position: usize,
    key: NavKey,
    navigation: Navigation,
    scope: &FocusScope<T::Id>,
    rtl: bool,
) -> Option<T::Id> {
    let n = members.len();
    match key {
        NavKey::Home => return members.first().copied(),
        NavKey::End => return members.last().copied(),
        _ => {}
    }
    if navigation == Navigation::Grid {
        return grid_step(tree, members, position, key);
    }
    let forward = match key {
        NavKey::Down => true,
        NavKey::Up => false,
        NavKey::Right => !rtl,
        NavKey::Left => rtl,
        NavKey::Home | NavKey::End => return None,
    };
    let index = if forward {
        if position + 1 < n {
            position + 1
        } else if scope.wrap {
            0
        } else {
            return None;
        }
    } else if position > 0 {
        position - 1
    } else if scope.wrap {
        n.checked_sub(1)?
    } else {
        return None;
    };
    members.get(index).copied()
}

/// Geometric movement (06 §7.10 item 4, `grid`): candidates lie ahead
/// along the arrow; the least `|along| + 2 × |across|` wins, ties to the
/// earlier member.
fn grid_step<T: FocusTree>(tree: &T, members: &[T::Id], position: usize, key: NavKey) -> Option<T::Id> {
    let center = |id| {
        let r: Rect = tree.bounds(id);
        (f64::from(r.x) + f64::from(r.width) / 2.0, f64::from(r.y) + f64::from(r.height) / 2.0)
    };
    let (dx, dy) = match key {
        NavKey::Up => (0.0, -1.0),
        NavKey::Down => (0.0, 1.0),
        NavKey::Left => (-1.0, 0.0),
        NavKey::Right => (1.0, 0.0),
        NavKey::Home | NavKey::End => return None,
    };
    let from = center(*members.get(position)?);
    let mut best: Option<(f64, T::Id)> = None;
    for (index, &member) in members.iter().enumerate() {
        if index == position {
            continue;
        }
        let c = center(member);
        let (vx, vy) = (c.0 - from.0, c.1 - from.1);
        let along = vx * dx + vy * dy;
        if along <= 0.0 {
            continue;
        }
        let across = (vx * dy - vy * dx).abs();
        let cost = along + 2.0 * across;
        if best.is_none_or(|(b, _)| cost < b) {
            best = Some((cost, member));
        }
    }
    best.map(|(_, id)| id)
}

#[cfg(test)]
impl<I: Copy + PartialEq> Focus<I> {
    pub(crate) fn oracle_snapshot(
        &self,
        thing: &mut impl FnMut(I) -> crate::runtime::OracleValue,
    ) -> crate::runtime::OracleValue {
        use crate::runtime::oracle::{boolean, optional, record, sequence};
        record([
            ("focused", optional(self.focused, |f| oracle_target(f, thing))),
            ("last-holder", optional(self.last_holder, &mut *thing)),
            (
                "previous",
                sequence(self.previous.iter().map(|(scope, target)| {
                    record([("scope", thing(*scope)), ("target", optional(*target, &mut *thing))])
                })),
            ),
            (
                "last-focused",
                sequence(
                    self.last_focused.iter().map(|(scope, target)| {
                        record([("scope", thing(*scope)), ("target", thing(*target))])
                    }),
                ),
            ),
            ("moved-by-keyboard", boolean(self.moved_by_keyboard)),
            ("keyboard-since-move", boolean(self.keyboard_since_move)),
        ])
    }
}
#[cfg(test)]
pub(crate) fn oracle_target<I: Copy>(
    target: FocusTarget<I>,
    thing: &mut impl FnMut(I) -> crate::runtime::OracleValue,
) -> crate::runtime::OracleValue {
    use crate::runtime::oracle::{record, uint};
    match target {
        FocusTarget::Thing(t) => record([("thing", thing(t))]),
        FocusTarget::Link(t, i) => record([("thing", thing(t)), ("link", uint(u64::from(i)))]),
    }
}

#[cfg(test)]
mod tests {
    use desen_frame::Modifiers;

    use super::*;

    #[derive(Clone)]
    struct Node {
        parent: Option<u32>,
        children: Vec<u32>,
        focusable: bool,
        order: f64,
        scope: Option<FocusScope<u32>>,
        links: u32,
        selected: bool,
        bounds: Rect,
        rtl: bool,
    }

    struct Tree {
        nodes: Vec<Node>,
        root: u32,
    }

    fn scope(navigation: Option<Navigation>) -> FocusScope<u32> {
        FocusScope {
            trap: false,
            navigation,
            wrap: false,
            typeahead: false,
            entry: Entry::First,
            restore: Restore::Previous,
        }
    }

    impl Tree {
        fn new() -> Self {
            let root = Node {
                parent: None,
                children: Vec::new(),
                focusable: false,
                order: 0.0,
                scope: None,
                links: 0,
                selected: false,
                bounds: Rect::default(),
                rtl: false,
            };
            Tree { nodes: vec![root], root: 0 }
        }

        fn add(&mut self, parent: u32, focusable: bool) -> u32 {
            let id = self.nodes.len() as u32;
            let mut node = self.nodes[0].clone();
            node.parent = Some(parent);
            node.children.clear();
            node.focusable = focusable;
            self.nodes.push(node);
            self.nodes[parent as usize].children.push(id);
            id
        }

        fn node(&mut self, id: u32) -> &mut Node {
            &mut self.nodes[id as usize]
        }

        /// 0 root: 1 button; 2 group [3 (order 1), 4 (order 0)]; 5 text
        /// with two links; 6 list [7, 8, 9]; 10 dialog [11, 12].
        fn sample() -> Self {
            let mut t = Tree::new();
            t.add(0, true);
            let group = t.add(0, false);
            let late = t.add(group, true);
            t.node(late).order = 1.0;
            t.add(group, true);
            let text = t.add(0, false);
            t.node(text).links = 2;
            let list = t.add(0, false);
            t.node(list).scope = Some(scope(Some(Navigation::VerticalArrows)));
            for _ in 0..3 {
                t.add(list, true);
            }
            let dialog = t.add(0, false);
            t.node(dialog).scope = Some(FocusScope { trap: true, ..scope(None) });
            t.add(dialog, true);
            t.add(dialog, true);
            t
        }
    }

    impl FocusTree for Tree {
        type Id = u32;
        fn root(&self) -> u32 {
            self.root
        }
        fn parent(&self, id: u32) -> Option<u32> {
            self.nodes.get(id as usize).and_then(|n| n.parent)
        }
        fn child_count(&self, id: u32) -> usize {
            self.nodes.get(id as usize).map_or(0, |n| n.children.len())
        }
        fn child(&self, id: u32, index: usize) -> Option<u32> {
            self.nodes.get(id as usize).and_then(|n| n.children.get(index).copied())
        }
        fn focusable(&self, id: u32) -> bool {
            self.nodes.get(id as usize).is_some_and(|n| n.focusable)
        }
        fn focus_order(&self, id: u32) -> f64 {
            self.nodes.get(id as usize).map_or(0.0, |n| n.order)
        }
        fn scope(&self, id: u32) -> Option<FocusScope<u32>> {
            self.nodes.get(id as usize).and_then(|n| n.scope)
        }
        fn link_stops(&self, id: u32) -> u32 {
            self.nodes.get(id as usize).map_or(0, |n| n.links)
        }
        fn selected(&self, id: u32) -> bool {
            self.nodes.get(id as usize).is_some_and(|n| n.selected)
        }
        fn bounds(&self, id: u32) -> Rect {
            self.nodes.get(id as usize).map_or(Rect::default(), |n| n.bounds)
        }
        fn rtl(&self, id: u32) -> bool {
            self.nodes.get(id as usize).is_some_and(|n| n.rtl)
        }
    }

    use FocusTarget::{Link, Thing};

    fn tab_all(
        tree: &Tree,
        focus: &mut Focus<u32>,
        direction: TabDirection,
        n: usize,
    ) -> Vec<FocusTarget<u32>> {
        let mut seen = Vec::new();
        for _ in 0..n {
            let next = focus.tab(tree, direction).unwrap();
            focus.set(tree, Some(next), TaskModality::Keyboard);
            seen.push(next);
        }
        seen
    }

    #[test]
    fn tab_order_follows_focus_order_links_and_roving_scopes() {
        let tree = Tree::sample();
        let mut focus = Focus::new();
        let order = tab_all(&tree, &mut focus, TabDirection::Forward, 9);
        assert_eq!(
            order,
            [Thing(1), Thing(4), Thing(3), Link(5, 0), Link(5, 1), Thing(7), Thing(11), Thing(12), Thing(11)]
        );
        let mut focus = Focus::new();
        let order = tab_all(&tree, &mut focus, TabDirection::Backward, 3);
        assert_eq!(order, [Thing(12), Thing(11), Thing(12)]);
    }

    #[test]
    fn tab_leaves_a_roving_scope_whole() {
        let tree = Tree::sample();
        let mut focus = Focus::new();
        focus.set(&tree, Some(Thing(8)), TaskModality::Pointer);
        assert_eq!(focus.tab(&tree, TabDirection::Forward), Some(Thing(11)));
        assert_eq!(focus.tab(&tree, TabDirection::Backward), Some(Link(5, 1)));
    }

    #[test]
    fn roving_entry_members() {
        let mut tree = Tree::sample();
        let mut focus = Focus::new();
        focus.set(&tree, Some(Link(5, 1)), TaskModality::Keyboard);
        let entry = |tree: &mut Tree, entry| {
            if let Some(scope) = tree.node(6).scope.as_mut() {
                scope.entry = entry;
            }
        };
        entry(&mut tree, Entry::Last);
        assert_eq!(focus.tab(&tree, TabDirection::Forward), Some(Thing(9)));
        entry(&mut tree, Entry::Selected);
        tree.node(8).selected = true;
        assert_eq!(focus.tab(&tree, TabDirection::Forward), Some(Thing(8)));
        tree.node(8).selected = false;
        assert_eq!(focus.tab(&tree, TabDirection::Forward), Some(Thing(7)));
        entry(&mut tree, Entry::LastFocused);
        focus.set(&tree, Some(Thing(9)), TaskModality::Pointer);
        focus.set(&tree, Some(Thing(1)), TaskModality::Pointer);
        focus.set(&tree, Some(Link(5, 1)), TaskModality::Pointer);
        assert_eq!(focus.tab(&tree, TabDirection::Forward), Some(Thing(9)));
        focus.forget(9);
        assert_eq!(focus.tab(&tree, TabDirection::Forward), Some(Thing(7)));
    }

    #[test]
    fn traps_keep_tab_inside() {
        let tree = Tree::sample();
        let mut focus = Focus::new();
        focus.set(&tree, Some(Thing(12)), TaskModality::Keyboard);
        assert_eq!(focus.tab(&tree, TabDirection::Forward), Some(Thing(11)));
        focus.set(&tree, Some(Thing(11)), TaskModality::Keyboard);
        assert_eq!(focus.tab(&tree, TabDirection::Backward), Some(Thing(12)));
    }

    #[test]
    fn tab_from_a_thing_that_is_no_longer_a_stop() {
        let mut tree = Tree::sample();
        let mut focus = Focus::new();
        focus.set(&tree, Some(Thing(4)), TaskModality::Keyboard);
        tree.node(4).focusable = false;
        assert_eq!(focus.tab(&tree, TabDirection::Forward), Some(Thing(3)));
        assert_eq!(focus.tab(&tree, TabDirection::Backward), Some(Thing(1)));
        let empty = Tree::new();
        assert_eq!(Focus::<u32>::new().tab(&empty, TabDirection::Forward), None);
    }

    #[test]
    fn request_resolution() {
        let tree = Tree::sample();
        let focus = Focus::new();
        assert_eq!(focus.resolve_request(&tree, 1), Some(1));
        assert_eq!(focus.resolve_request(&tree, 6), Some(7));
        assert_eq!(focus.resolve_request(&tree, 2), Some(4));
        assert_eq!(focus.resolve_request(&tree, 0), Some(1));
        assert_eq!(focus.resolve_request(&tree, 5), None);
    }

    #[test]
    fn press_focus_finds_the_innermost_focusable() {
        let mut tree = Tree::sample();
        assert_eq!(press_focus(&tree, 3), Some(3));
        assert_eq!(press_focus(&tree, 5), None);
        let inner = tree.add(1, false);
        assert_eq!(press_focus(&tree, inner), Some(1));
    }

    #[test]
    fn loss_restores_or_falls_back() {
        let mut tree = Tree::sample();
        let mut focus = Focus::new();
        focus.set(&tree, Some(Thing(1)), TaskModality::Pointer);
        focus.set(&tree, Some(Thing(11)), TaskModality::Keyboard);
        focus.set(&tree, Some(Thing(12)), TaskModality::Keyboard);
        let closed = ClosedScope { scope: 10, restore: Restore::Previous };
        assert_eq!(focus.resolve_loss(&tree, Some(closed), Some(0)), Some(1));
        let closed = ClosedScope { scope: 10, restore: Restore::Thing(3) };
        assert_eq!(focus.resolve_loss(&tree, Some(closed), Some(0)), Some(3));
        let closed = ClosedScope { scope: 10, restore: Restore::Thing(5) };
        assert_eq!(focus.resolve_loss(&tree, Some(closed), Some(0)), None);
        tree.node(10).focusable = true;
        let closed = ClosedScope { scope: 10, restore: Restore::Skip };
        assert_eq!(focus.resolve_loss(&tree, Some(closed), Some(10)), Some(10));
        assert_eq!(focus.resolve_loss(&tree, None, None), None);
    }

    #[test]
    fn previous_is_recorded_only_when_entering_from_outside() {
        let tree = Tree::sample();
        let mut focus = Focus::new();
        focus.set(&tree, Some(Thing(1)), TaskModality::Pointer);
        focus.set(&tree, Some(Thing(7)), TaskModality::Pointer);
        focus.set(&tree, Some(Thing(8)), TaskModality::Pointer);
        let closed = ClosedScope { scope: 6, restore: Restore::Previous };
        assert_eq!(focus.resolve_loss(&tree, Some(closed), None), Some(1));
        assert_eq!(focus.last_holder(), Some(8));
    }

    fn key(name: &str) -> KeyInput {
        KeyInput {
            kind: KeyPhase::Down,
            key: name.to_string(),
            physical: name.to_string(),
            text: None,
            repeat: false,
            modifiers: Modifiers::default(),
            clipboard: None,
        }
    }

    #[test]
    fn nav_keys() {
        assert_eq!(nav_key(&key("ArrowUp")), Some(NavKey::Up));
        assert_eq!(nav_key(&key("End")), Some(NavKey::End));
        assert_eq!(nav_key(&key("Tab")), None);
        let mut alt = key("ArrowUp");
        alt.modifiers.alt = true;
        assert_eq!(nav_key(&alt), None);
    }

    #[test]
    fn arrow_navigation_in_a_scope() {
        let mut tree = Tree::sample();
        let mut focus = Focus::new();
        focus.set(&tree, Some(Thing(7)), TaskModality::Keyboard);
        assert_eq!(focus.navigate(&tree, NavKey::Down), Some(NavOutcome { scope: 6, target: Some(8) }));
        assert_eq!(focus.navigate(&tree, NavKey::Up), Some(NavOutcome { scope: 6, target: None }));
        assert_eq!(focus.navigate(&tree, NavKey::End), Some(NavOutcome { scope: 6, target: Some(9) }));
        assert_eq!(focus.navigate(&tree, NavKey::Left), None);
        if let Some(scope) = tree.node(6).scope.as_mut() {
            scope.wrap = true;
        }
        assert_eq!(focus.navigate(&tree, NavKey::Up), Some(NavOutcome { scope: 6, target: Some(9) }));
        tree.node(8).focusable = false;
        assert_eq!(focus.navigate(&tree, NavKey::Down), Some(NavOutcome { scope: 6, target: Some(9) }));
        focus.set(&tree, Some(Thing(1)), TaskModality::Keyboard);
        assert_eq!(focus.navigate(&tree, NavKey::Down), None);
        assert_eq!(Focus::<u32>::new().navigate(&tree, NavKey::Down), None);
    }

    #[test]
    fn horizontal_arrows_mirror_in_rtl() {
        let mut tree = Tree::sample();
        if let Some(scope) = tree.node(6).scope.as_mut() {
            scope.navigation = Some(Navigation::HorizontalArrows);
        }
        let mut focus = Focus::new();
        focus.set(&tree, Some(Thing(8)), TaskModality::Keyboard);
        assert_eq!(focus.navigate(&tree, NavKey::Right).and_then(|o| o.target), Some(9));
        tree.node(6).rtl = true;
        assert_eq!(focus.navigate(&tree, NavKey::Right).and_then(|o| o.target), Some(7));
        assert_eq!(focus.navigate(&tree, NavKey::Down), None);
    }

    #[test]
    fn nested_scopes_pass_keys_outward_but_not_past_traps() {
        let mut tree = Tree::sample();
        // A horizontal toolbar inside the vertical list's third item.
        let toolbar = tree.add(9, false);
        tree.node(toolbar).scope = Some(scope(Some(Navigation::HorizontalArrows)));
        let a = tree.add(toolbar, true);
        let b = tree.add(toolbar, true);
        let mut focus = Focus::new();
        focus.set(&tree, Some(Thing(a)), TaskModality::Keyboard);
        assert_eq!(
            focus.navigate(&tree, NavKey::Right),
            Some(NavOutcome { scope: toolbar, target: Some(b) })
        );
        assert_eq!(focus.navigate(&tree, NavKey::Up), Some(NavOutcome { scope: 6, target: Some(8) }));
        if let Some(s) = tree.node(toolbar).scope.as_mut() {
            s.trap = true;
        }
        assert_eq!(focus.navigate(&tree, NavKey::Up), None);
    }

    #[test]
    fn grid_navigation_is_geometric() {
        let mut tree = Tree::new();
        let grid = tree.add(0, false);
        tree.node(grid).scope = Some(scope(Some(Navigation::Grid)));
        let mut cells = Vec::new();
        for row in 0..2 {
            for col in 0..3 {
                let cell = tree.add(grid, true);
                tree.node(cell).bounds = Rect::new(col as f32 * 10.0, row as f32 * 10.0, 10.0, 10.0);
                cells.push(cell);
            }
        }
        tree.node(grid).rtl = true;
        let mut focus = Focus::new();
        focus.set(&tree, Some(Thing(cells[1])), TaskModality::Keyboard);
        let go = |focus: &Focus<u32>, key| focus.navigate(&tree, key).and_then(|o| o.target);
        assert_eq!(go(&focus, NavKey::Down), Some(cells[4]));
        assert_eq!(go(&focus, NavKey::Right), Some(cells[2]));
        assert_eq!(go(&focus, NavKey::Left), Some(cells[0]));
        assert_eq!(go(&focus, NavKey::Up), None);
        assert_eq!(go(&focus, NavKey::Home), Some(cells[0]));
    }

    #[test]
    fn focus_visible_follows_modality() {
        let tree = Tree::sample();
        let mut focus = Focus::new();
        assert!(!focus.focus_visible(true));
        focus.set(&tree, Some(Thing(1)), TaskModality::Keyboard);
        assert!(focus.focus_visible(false));
        focus.set(&tree, Some(Thing(3)), TaskModality::Pointer);
        assert!(!focus.focus_visible(false));
        assert!(focus.focus_visible(true));
        focus.modality_changed(false);
        assert!(!focus.focus_visible(false));
        focus.modality_changed(true);
        assert!(focus.focus_visible(false));
        focus.set(&tree, Some(Thing(4)), TaskModality::Assistive);
        assert!(!focus.focus_visible(false));
        focus.set(&tree, None, TaskModality::Keyboard);
        assert!(!focus.focus_visible(false));
    }

    #[test]
    fn forget_clears_memory() {
        let tree = Tree::sample();
        let mut focus = Focus::new();
        focus.set(&tree, Some(Thing(1)), TaskModality::Pointer);
        focus.set(&tree, Some(Thing(11)), TaskModality::Pointer);
        focus.forget(1);
        let closed = ClosedScope { scope: 10, restore: Restore::Previous };
        assert_eq!(focus.resolve_loss(&tree, Some(closed), Some(0)), None);
        focus.forget(11);
        assert_eq!(focus.focused(), None);
        assert_eq!(focus.last_holder(), None);
    }

    #[test]
    fn contains_walks_ancestors() {
        let tree = Tree::sample();
        assert!(contains(&tree, 2, 3));
        assert!(contains(&tree, 3, 3));
        assert!(!contains(&tree, 3, 2));
    }
}
