//! The semantics tree and its diff (spec 09 §5.9, §3.2 item 14; schema/05
//! A1–A4).
//!
//! After a frame's layout the listed things of the top layer make the tree
//! the shell turns into the platform's accessibility API: which things are
//! nodes and where they hang (A1), their roles (A2), states (A3) and names
//! (A4), their actions and their bounds. The core keeps the tree as the
//! shell has it and sends only a frame's difference: the nodes added, the
//! nodes with any field changed, the nodes removed, and the focused node.
//!
//! A thing's leaves are read once and kept while the scene says they read
//! what they read at the last walk (`Scene::unchanged_since`); the tree is
//! walked again only in a frame whose layout, scene or focus changed.
//!
//! Not in this engine (docs/mvp-subset.md): relations (A6) with the name
//! and the description they give, and so the description's fallbacks;
//! live regions and announcements (A5); `semantics.merge`; the
//! `level`, `position`, `set-size`, `orientation`, `shortcut` and
//! `language` rows; `value.now`, `.min` and `.max`; custom actions; and
//! the derivation of `state.invalid`, which reads validation readouts this
//! engine does not keep. Native M3 selection supplies derived `state.selected`.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use desen_frame::{Rect, SemanticsDiff, SemanticsNode};

use crate::layout;
use crate::leaf;
use crate::schema::Leaf;
use crate::value::Value;

use super::facts::{Facts, InputFacts};
use super::pipeline::{Entry, Pipeline, SceneLeaves};
use super::program::Program;
use super::scene::{Geometry, Reports, ThingId, same_tracker};
use super::style::Leaves;

/// The role of a static-text node (A1, A2); no `desen::Role` names it.
pub const STATIC_TEXT: &str = "static-text";

/// Roles named by their subtree's text (A4 item 3).
const CONTENT_NAMED: &[&str] = &[
    "button",
    "link",
    "checkbox",
    "radio",
    "switch",
    "tab",
    "option",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "treeitem",
    "cell",
    "gridcell",
    "columnheader",
    "rowheader",
    "heading",
    "tooltip",
];

pub(super) enum NameSource<'a> {
    Label(&'a Rc<str>),
    Content,
    Own(&'a Rc<str>),
    Placeholder(&'a Rc<str>),
    None,
}

/// The supported A4 sources, shared with focus-scope typeahead.
pub(super) fn name_source<'a>(
    role: &str,
    label: Option<&'a Rc<str>>,
    own: Option<&'a Rc<str>>,
    content: &str,
    placeholder: Option<&'a Rc<str>>,
) -> NameSource<'a> {
    if let Some(label) = label.filter(|label| gives(label)) {
        NameSource::Label(label)
    } else if CONTENT_NAMED.contains(&role) && gives(content) {
        NameSource::Content
    } else if let Some(own) = own.filter(|own| role == STATIC_TEXT && gives(own)) {
        NameSource::Own(own)
    } else if let Some(placeholder) = placeholder.filter(|placeholder| gives(placeholder)) {
        NameSource::Placeholder(placeholder)
    } else {
        NameSource::None
    }
}

pub(super) fn input_role(input: &InputFacts) -> &'static str {
    match (input.editable, &*input.keyboard_type) {
        (false, _) => STATIC_TEXT,
        (true, "search") => "searchbox",
        (true, _) => "textbox",
    }
}

/// Roles whose nodes hold no descendant nodes but focusable ones (A1).
const PRESENTATIONAL: &[&str] = &[
    "button",
    "checkbox",
    "radio",
    "switch",
    "tab",
    "option",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "img",
    "progressbar",
    "meter",
    "slider",
    "separator",
    "scrollbar",
];

/// The interactive roles (A7).
const INTERACTIVE: &[&str] = &[
    "button",
    "link",
    "checkbox",
    "radio",
    "switch",
    "slider",
    "spinbutton",
    "textbox",
    "searchbox",
    "combobox",
    "listbox",
    "option",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "tab",
    "treeitem",
    "gridcell",
];

/// The `has-popup` kinds (`desen::HasPopup`).
const POPUPS: &[&str] = &["menu", "listbox", "tree", "grid", "dialog"];

/// The actions of a node that can be activated (A1), and of one that
/// cannot.
const ACTIVATE: &[&str] = &["activate"];
const NO_ACTIONS: &[&str] = &[];

fn truth(b: bool) -> &'static str {
    if b { "true" } else { "false" }
}

/// A text that gives a name (A4): one with more than whitespace.
fn gives(text: &str) -> bool {
    !text.trim().is_empty()
}

fn text_of(value: Value) -> Rc<str> {
    match value {
        Value::Text(text) => text,
        _ => Rc::from(""),
    }
}

fn optional_text(value: Value) -> Option<Rc<str>> {
    match value {
        Value::Text(text) => Some(text),
        _ => None,
    }
}

fn flag(leaves: &mut dyn Leaves, leaf: Leaf) -> Option<bool> {
    match leaves.leaf(leaf) {
        Value::Boolean(b) => Some(b),
        _ => None,
    }
}

/// A `(boolean | mixed)?` state as its text.
fn tristate(leaves: &mut dyn Leaves, leaf: Leaf) -> Option<&'static str> {
    match leaves.leaf(leaf) {
        Value::Boolean(b) => Some(truth(b)),
        Value::Symbol(name) if &*name == "mixed" => Some("mixed"),
        _ => None,
    }
}

/// A viewport rect in window device px; f64 goes to f32 by round to
/// nearest even (09 §3.2 item 1).
fn device(rect: layout::Rect, density: f64) -> Rect {
    Rect::new(
        (rect.x * density) as f32,
        (rect.y * density) as f32,
        (rect.width * density) as f32,
        (rect.height * density) as f32,
    )
}

/// What a thing's own leaves give its place in the tree.
#[derive(Debug, Clone)]
struct Read {
    /// `accessibility.role` when set.
    role: Option<Rc<str>>,
    /// `accessibility.label` when set.
    label: Option<Rc<str>>,
    /// `content.text.value`.
    text: Rc<str>,
    /// `accessibility.semantics.hidden` as resolved.
    hidden: bool,
    /// `accessibility.semantics.modal`.
    modal: bool,
    /// `accessibility.reading-order`.
    order: f64,
    /// What only a node needs, read the first time the thing is one.
    detail: Option<Box<Detail>>,
}

/// The leaves only a node reads.
#[derive(Debug, Clone)]
struct Detail {
    /// `accessibility.description`.
    description: Option<Rc<str>>,
    /// `accessibility.value.text`.
    value: Option<Rc<str>>,
    /// A text input's `input.value` and `input.placeholder`.
    input_value: Option<Rc<str>>,
    placeholder: Option<Rc<str>>,
    /// `input.required`.
    required: bool,
    /// The `accessibility.state.*` leaves; `None` where unset.
    selected: Option<bool>,
    checked: Option<&'static str>,
    pressed: Option<&'static str>,
    expanded: Option<bool>,
    disabled: Option<bool>,
    busy: bool,
    readonly: Option<bool>,
    required_state: Option<bool>,
    invalid: Option<bool>,
    current: bool,
    has_popup: Option<&'static str>,
}

/// What a thing's definition gives, fixed while it stays mounted.
struct Lines {
    /// It has an `interaction.pointer.click` handler.
    click: bool,
    /// The `accessibility` leaves a line of it can set; `None` when any.
    accessibility: Option<Vec<Leaf>>,
    /// A line of it can set `input.required`.
    required: bool,
}

fn lines(program: &dyn Program, thing: ThingId) -> Lines {
    Lines {
        click: program.handles(thing, "interaction.pointer.click"),
        accessibility: program.assigned(thing, "accessibility."),
        required: program.assigned(thing, "input.required").is_none_or(|leaves| !leaves.is_empty()),
    }
}

/// A thing's leaves, where an `accessibility` leaf no line of the thing can
/// set reads unset: it is its schema default, `none`, `false` or `0`,
/// which is what an unset value stands for here.
struct Own<'s, 'g, 'l> {
    leaves: SceneLeaves<'s, 'g>,
    assigned: Option<&'l [Leaf]>,
}

impl Leaves for Own<'_, '_, '_> {
    fn selected(&mut self) -> bool {
        self.leaves.selected()
    }

    fn leaf(&mut self, leaf: Leaf) -> Value {
        if let Some(assigned) = self.assigned
            && leaf.path().starts_with("accessibility.")
            && !assigned.contains(&leaf)
        {
            return Value::None;
        }
        self.leaves.leaf(leaf)
    }
}

fn own<'s, 'g, 'l>(
    program: &'s mut dyn Program,
    geometry: &'g Geometry<'g>,
    thing: ThingId,
    lines: &'l Lines,
    read: &'s mut Vec<Leaf>,
) -> Own<'s, 'g, 'l> {
    let leaves = SceneLeaves { scene: program.as_scene(), geometry, thing, read: Some(read) };
    Own { leaves, assigned: lines.accessibility.as_deref() }
}

fn read(
    program: &mut dyn Program,
    geometry: &Geometry<'_>,
    thing: ThingId,
    lines: &Lines,
    read: &mut Vec<Leaf>,
) -> Read {
    let overlay = program.overlay_root(thing);
    let leaves = &mut own(program, geometry, thing, lines, read);
    Read {
        role: match leaves.leaf(leaf!("accessibility.role")) {
            Value::Symbol(role) => Some(role),
            _ => None,
        },
        label: optional_text(leaves.leaf(leaf!("accessibility.label"))),
        text: text_of(leaves.leaf(leaf!("content.text.value"))),
        hidden: flag(leaves, leaf!("accessibility.semantics.hidden")) == Some(true),
        modal: overlay || flag(leaves, leaf!("accessibility.semantics.modal")) == Some(true),
        order: match leaves.leaf(leaf!("accessibility.reading-order")) {
            Value::Number(x) if x.is_finite() => x,
            _ => 0.0,
        },
        detail: None,
    }
}

fn detail(
    program: &mut dyn Program,
    geometry: &Geometry<'_>,
    thing: ThingId,
    lines: &Lines,
    input: bool,
    read: &mut Vec<Leaf>,
) -> Detail {
    let leaves = &mut own(program, geometry, thing, lines, read);
    let (input_value, placeholder) = if input {
        (
            Some(text_of(leaves.leaf(leaf!("input.value")))),
            Some(text_of(leaves.leaf(leaf!("input.placeholder")))),
        )
    } else {
        (None, None)
    };
    Detail {
        description: optional_text(leaves.leaf(leaf!("accessibility.description"))),
        value: optional_text(leaves.leaf(leaf!("accessibility.value.text"))),
        input_value,
        placeholder,
        // A3's derivation of `required` reads it on every node; where no
        // line can set it, it is its default, false.
        required: lines.required && flag(leaves, leaf!("input.required")) == Some(true),
        selected: flag(leaves, leaf!("accessibility.state.selected")).or_else(|| {
            (flag(leaves, leaf!("manipulation.selectable")) == Some(true)).then(|| leaves.selected())
        }),
        checked: tristate(leaves, leaf!("accessibility.state.checked")),
        pressed: tristate(leaves, leaf!("accessibility.state.pressed")),
        expanded: flag(leaves, leaf!("accessibility.state.expanded")),
        disabled: flag(leaves, leaf!("accessibility.state.disabled")),
        busy: flag(leaves, leaf!("accessibility.state.busy")) == Some(true),
        readonly: flag(leaves, leaf!("accessibility.state.readonly")),
        required_state: flag(leaves, leaf!("accessibility.state.required")),
        invalid: flag(leaves, leaf!("accessibility.state.invalid")),
        current: flag(leaves, leaf!("accessibility.state.current")) == Some(true),
        has_popup: match leaves.leaf(leaf!("accessibility.state.has-popup")) {
            Value::Symbol(kind) => POPUPS.iter().copied().find(|p| **p == *kind),
            _ => None,
        },
    }
}

/// A node's role: the written one, or one A2 derives.
#[derive(Debug, Clone, Copy)]
enum Role<'r> {
    Written(&'r Rc<str>),
    Derived(&'static str),
}

impl Role<'_> {
    fn as_str(&self) -> &str {
        match self {
            Role::Written(role) => role,
            Role::Derived(role) => role,
        }
    }
}

/// A thing's role (A2); `None` when it is not a node (A1). Unwritten, a
/// text input is a `textbox` (`searchbox` for the `search` keyboard), an
/// input that only displays and a thing with text are static text, and
/// any other focusable or labelled thing is a `group`.
fn role<'r>(read: &'r Read, facts: &Facts) -> Option<Role<'r>> {
    if let Some(role) = &read.role {
        return Some(Role::Written(role));
    }
    if let Some(input) = &facts.input {
        return Some(Role::Derived(input_role(input)));
    }
    if !read.text.is_empty() {
        return Some(Role::Derived(STATIC_TEXT));
    }
    (facts.can_focus() || read.label.is_some()).then_some(Role::Derived("group"))
}

/// A node's states in row order (A3), at most one per row.
#[derive(Debug, Clone, Copy, Default)]
struct States {
    list: [(&'static str, &'static str); 11],
    len: usize,
}

impl States {
    fn as_slice(&self) -> &[(&'static str, &'static str)] {
        self.list.get(..self.len).unwrap_or_default()
    }
}

impl PartialEq for States {
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

/// The states of a node (A3). A state whose leaf is unset takes the row's
/// derivation, and a row without one leaves the state out; `busy` and
/// `current` always have a value.
fn states(detail: &Detail, facts: &Facts) -> States {
    let locked = facts.input.as_ref().is_some_and(|input| input.readonly || !facts.editable_subtree);
    let all = [
        ("selected", detail.selected.map(truth)),
        ("checked", detail.checked),
        ("pressed", detail.pressed),
        ("expanded", detail.expanded.map(truth)),
        // E2: disabled while the effective `existence.enabled` is false.
        ("disabled", Some(truth(detail.disabled.unwrap_or(!facts.active)))),
        ("busy", Some(truth(detail.busy))),
        // A text input that is `input.readonly` or locked by
        // `manipulation.editable`.
        ("readonly", Some(truth(detail.readonly.unwrap_or(locked)))),
        ("required", Some(truth(detail.required_state.unwrap_or(detail.required)))),
        ("invalid", detail.invalid.map(truth)),
        ("current", Some(truth(detail.current))),
        ("has-popup", detail.has_popup),
    ];
    let mut states = States::default();
    for (name, value) in all {
        if let Some(value) = value
            && let Some(slot) = states.list.get_mut(states.len)
        {
            *slot = (name, value);
            states.len += 1;
        }
    }
    states
}

/// The text of a node field: a leaf's, or a fixed one.
#[derive(Debug, Clone)]
enum Shared {
    Fixed(&'static str),
    Leaf(Rc<str>),
}

impl Shared {
    fn as_str(&self) -> &str {
        match self {
            Shared::Fixed(text) => text,
            Shared::Leaf(text) => text,
        }
    }
}

impl PartialEq for Shared {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

/// A node as the shell has it, in the form a walk makes and compares.
#[derive(Debug, Clone, PartialEq)]
struct Sent {
    id: Rc<str>,
    parent: Option<Rc<str>>,
    index: u32,
    role: Shared,
    name: Shared,
    description: Shared,
    value: Option<Shared>,
    states: States,
    actions: &'static [&'static str],
    bounds: Rect,
    protected: bool,
}

impl Sent {
    /// The node as it crosses the boundary: relations and live regions
    /// (A5, A6) are not in this engine.
    fn node(&self) -> SemanticsNode {
        SemanticsNode {
            id: self.id.to_string(),
            parent: self.parent.as_deref().map(str::to_string),
            index: self.index,
            role: self.role.as_str().to_string(),
            name: self.name.as_str().to_string(),
            description: self.description.as_str().to_string(),
            value: self.value.as_ref().map(|v| v.as_str().to_string()),
            states: self.states.as_slice().iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            relations: Vec::new(),
            actions: self.actions.iter().map(|a| a.to_string()).collect(),
            bounds: self.bounds,
            live: None,
            protected: self.protected,
        }
    }
}

/// A layout slot's thing and what it gave the tree.
struct Kept {
    thing: ThingId,
    /// The last walk that listed it, and the last one it was a node in.
    listed: u64,
    noded: u64,
    lines: Lines,
    read: Read,
    /// Only the leaves this consumer read, including its node details.
    leaves: Vec<Leaf>,
    resolved: Option<crate::runtime::ResolvedReads>,
    input: bool,
    /// Its node as the shell has it, and the entry facts it was made with.
    sent: Option<Sent>,
    sent_facts: Option<Facts>,
    /// The last walk that read `read` or its node details.
    read_walk: u64,
    /// The scene reported its reads as touched (`Scene::take_touched`).
    touched: bool,
}

/// Where a listed thing stands in this walk.
#[derive(Debug, Clone, Copy, Default)]
struct Place {
    /// Effectively visible and not under `semantics.hidden`: its subtree
    /// can hold nodes and its text can name one.
    shown: bool,
    hidden: bool,
    /// It is the modal or inside it; true for all when there is none.
    inside: bool,
    /// Under a node with presentational children (A1).
    presentational: bool,
    node: bool,
    order: f64,
}

/// A node of this walk.
#[derive(Debug, Clone)]
struct Built {
    /// Its thing's index in the pipeline's entries.
    entry: usize,
    id: Rc<str>,
    /// The parent node's index in the walk's nodes.
    parent: Option<usize>,
    index: u32,
    children: u32,
}

/// The text of a thing's subtree in reading order, joined with spaces
/// (A4 item 3): the non-blank `content.text.value` of every shown
/// descendant-or-self.
fn subtree_text(
    start: usize,
    entries: &[Entry],
    places: &[Place],
    pipeline: &Pipeline,
    sorted: &Sorted,
    kept: &[Option<Kept>],
    out: &mut String,
) {
    out.clear();
    let mut stack = vec![start];
    while let Some(index) = stack.pop() {
        let (Some(place), Some(entry)) = (places.get(index), entries.get(index)) else { continue };
        if !place.shown {
            continue;
        }
        if let Some(Some(kept)) = kept.get(entry.node as usize)
            && gives(&kept.read.text)
        {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(&kept.read.text);
        }
        stack.extend(sorted.children(pipeline, index).iter().rev());
    }
}

/// Things' children in reading order: the layout's child order, except
/// where the walk sorted siblings by `accessibility.reading-order`.
#[derive(Default)]
struct Sorted {
    kids: Vec<usize>,
    /// By entry: its sorted children's range in `kids`.
    ranges: Vec<Option<(usize, usize)>>,
}

impl Sorted {
    fn children<'a>(&'a self, pipeline: &'a Pipeline, index: usize) -> &'a [usize] {
        match self.ranges.get(index).copied().flatten() {
            Some((from, to)) => self.kids.get(from..to).unwrap_or_default(),
            None => pipeline.children_of(index),
        }
    }
}

#[cfg(test)]
std::thread_local! {
    static NODE_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static COPIED_SIBLINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The nodes walks made since the last call.
#[cfg(test)]
pub(super) fn take_node_builds() -> usize {
    NODE_BUILDS.with(|builds| builds.replace(0))
}

/// The siblings walks copied to sort since the last call.
#[cfg(test)]
pub(super) fn take_copied_siblings() -> usize {
    COPIED_SIBLINGS.with(|copied| copied.replace(0))
}

/// Whether a sibling has an `accessibility.reading-order` of its own.
fn reading_ordered(siblings: &[usize], places: &[Place]) -> bool {
    siblings.iter().any(|i| places.get(*i).is_some_and(|p| p.order != 0.0))
}

/// Sorts siblings by `accessibility.reading-order`, ties in child order.
fn by_reading_order(siblings: &mut [usize], places: &[Place]) {
    if reading_ordered(siblings, places) {
        sort_reading(siblings, |index| places.get(*index).map_or(0.0, |p| p.order));
    }
}

/// Native TX13 and semantics share signed-zero ordering and stable child ties.
pub(super) fn sort_reading<T>(siblings: &mut [T], order: impl Fn(&T) -> f64) {
    siblings.sort_by(|a, b| order(a).total_cmp(&order(b)));
}

/// The semantics tree as the shell has it, and what each listed thing gave
/// it.
#[derive(Default)]
pub struct Semantics {
    /// By layout node id: the thing in that slot and what it gave.
    kept: Vec<Option<Kept>>,
    walks: u64,
    /// The scene's mark after the last walk's reads.
    mark: Option<u64>,
    /// The scene version and the focused thing at the last walk.
    version: Option<u64>,
    focused: Option<ThingId>,
    focused_run: Option<(ThingId, usize)>,
    walked: bool,
    /// The focused node as last sent.
    focus: Option<String>,
    places: Vec<Place>,
    sorted: Sorted,
    built: Vec<Built>,
    name: String,
    link_nodes: BTreeMap<String, SemanticsNode>,
    link_targets: BTreeMap<String, (ThingId, usize)>,
    /// This walk's touched reports and the handles they are about.
    reports: Reports,
    tracker: Option<Rc<()>>,
    touched: Vec<ThingId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SourceAnchor {
    pub parent: Option<String>,
    pub index: u32,
    pub order: usize,
    pub presentational: bool,
}

impl Semantics {
    #[cfg(test)]
    pub(super) fn oracle_evict_caches(&mut self) {
        self.mark = None;
        self.version = None;
        for kept in self.kept.iter_mut().flatten() {
            kept.resolved = None;
            kept.leaves = Vec::new();
            kept.read.detail = None;
            kept.touched = true;
        }
        // Sent nodes/focus/places remain the shell's actual last baseline.
        // The next walk rebuilds all source inputs before comparing it.
    }
    pub(super) fn native_nodes(&self) -> Vec<SemanticsNode> {
        self.kept
            .iter()
            .flatten()
            .filter_map(|kept| kept.sent.as_ref().map(Sent::node))
            .chain(self.link_nodes.values().cloned())
            .collect()
    }
    pub(super) fn native_focus(&self) -> Option<&String> {
        self.focus.as_ref()
    }
    pub(super) fn native_walk(&self) -> u64 {
        self.walks
    }
    pub(super) fn target(&self, id: &str) -> Option<ThingId> {
        self.link_targets.get(id).map(|(thing, _)| *thing).or_else(|| {
            self.kept
                .iter()
                .flatten()
                .find(|kept| kept.sent.as_ref().is_some_and(|sent| sent.id.as_ref() == id))
                .map(|kept| kept.thing)
        })
    }
    pub(super) fn source_anchor(&self, pipeline: &Pipeline, thing: ThingId) -> Option<SourceAnchor> {
        let entries = &pipeline.entries;
        let index = entries.iter().position(|entry| entry.thing == thing)?;
        let place = self.places.get(index)?;
        if !place.shown || !place.inside || place.hidden {
            return None;
        }
        let mut roots: Vec<_> =
            entries.iter().enumerate().filter(|(_, entry)| entry.parent.is_none()).map(|(i, _)| i).collect();
        by_reading_order(&mut roots, &self.places);
        let mut stack: Vec<_> = roots.into_iter().rev().map(|index| (index, false)).collect();
        let mut starts = vec![0; entries.len()];
        let mut ends = vec![0; entries.len()];
        let mut order = 0;
        while let Some((at, exit)) = stack.pop() {
            if exit {
                ends[at] = order;
                order += 1;
                continue;
            }
            starts[at] = order;
            order += 1;
            stack.push((at, true));
            stack.extend(self.sorted.children(pipeline, at).iter().rev().map(|&child| (child, false)));
        }
        let own = self.built.iter().find(|built| built.entry == index);
        let mut ancestor = entries.get(index).and_then(|entry| entry.parent);
        let mut holder = own;
        while holder.is_none() {
            let Some(at) = ancestor else { break };
            holder = self.built.iter().find(|built| built.entry == at);
            ancestor = entries.get(at).and_then(|entry| entry.parent);
        }
        let parent = holder.map(|built| built.id.to_string());
        let sent = self.kept.iter().flatten().filter_map(|kept| kept.sent.as_ref());
        let last = sent
            .filter(|node| node.parent.as_deref() == parent.as_deref())
            .map(|node| node.index.saturating_add(1))
            .chain(
                self.link_nodes
                    .values()
                    .filter(|node| node.parent == parent)
                    .map(|node| node.index.saturating_add(1)),
            )
            .max()
            .unwrap_or(0);
        let next = if own.is_some() {
            last
        } else {
            self.built
                .iter()
                .filter(|built| starts[built.entry] > ends[index])
                .filter_map(|built| {
                    entries
                        .get(built.entry)
                        .and_then(|entry| self.kept.get(entry.node as usize))
                        .and_then(Option::as_ref)
                        .and_then(|kept| kept.sent.as_ref())
                        .filter(|node| node.parent.as_deref() == parent.as_deref())
                        .map(|node| (starts[built.entry], node.index))
                })
                .min_by_key(|(at, _)| *at)
                .map_or(last, |(_, index)| index)
        };
        Some(SourceAnchor { parent, index: next, order: ends[index], presentational: place.presentational })
    }
    pub fn new() -> Self {
        Semantics::default()
    }

    /// This frame's diff (09 §5.9), `None` when no node changed and the
    /// focus did not move (09 §3.2 item 14). `laid_out` says whether layout
    /// ran in this frame: without it, and with the scene and the focus as
    /// they were, nothing can have changed.
    pub fn update(
        &mut self,
        program: &mut dyn Program,
        pipeline: &Pipeline,
        density: f64,
        focused: Option<ThingId>,
        laid_out: bool,
    ) -> Option<SemanticsDiff> {
        self.update_link_focus(program, pipeline, density, focused, None, laid_out)
    }

    pub(super) fn link_target(&self, id: &str) -> Option<(ThingId, usize)> {
        self.link_targets.get(id).copied()
    }

    pub(super) fn update_link_focus(
        &mut self,
        program: &mut dyn Program,
        pipeline: &Pipeline,
        density: f64,
        focused: Option<ThingId>,
        focused_run: Option<(ThingId, usize)>,
        laid_out: bool,
    ) -> Option<SemanticsDiff> {
        let version = program.version();
        // The version says nothing about a scene that reads another runtime.
        let same = version.is_some()
            && version == self.version
            && super::scene::same_scene(program.read_tracker().as_ref(), self.tracker.as_ref());
        if self.walked && !laid_out && same && focused == self.focused && focused_run == self.focused_run {
            return None;
        }
        let diff = self.walk(program, pipeline, density, focused, focused_run, same);
        self.walked = true;
        // Reading leaves may add graph nodes: the version after the walk
        // is the one the next frame compares with.
        self.version = program.version();
        self.focused = focused;
        self.focused_run = focused_run;
        diff
    }

    /// `same`: the scene has not changed since the last walk, so every
    /// listed thing's leaves read as they did.
    fn walk(
        &mut self,
        program: &mut dyn Program,
        pipeline: &Pipeline,
        density: f64,
        focused: Option<ThingId>,
        focused_run: Option<(ThingId, usize)>,
        same: bool,
    ) -> Option<SemanticsDiff> {
        self.walks = self.walks.wrapping_add(1).max(1);
        let walk = self.walks;
        let entries = pipeline.entries.as_slice();
        let geometry = pipeline.geometry();
        // Nodes the shell has that this walk does not make again.
        let mut gone: Vec<Sent> = Vec::new();

        // Each listed thing's leaves, kept while they read the same. Others
        // read leaves too (layout, paint, input), so a leaf that is current
        // may still have changed since this walk last read it. Retained
        // reads the scene does not report as touched read as before.
        let mark = self.mark;
        let tracker = program.take_touched(&self.reports, &mut self.touched);
        let tracked = same_tracker(tracker.as_ref(), self.tracker.as_ref());
        self.tracker = tracker;
        for &thing in &self.touched {
            let Some(node) = pipeline.node_of(thing) else { continue };
            if let Some(Some(kept)) = self.kept.get_mut(node as usize)
                && kept.thing == thing
            {
                kept.touched = true;
            }
        }
        for entry in entries {
            // E1 excludes the entire invisible subtree from semantics.
            // Its old nodes leave below; a reveal prepares current leaves.
            if !entry.facts.shown || program.navigation_covered(entry.thing) {
                continue;
            }
            let slot = entry.node as usize;
            if self.kept.len() <= slot {
                self.kept.resize_with(slot + 1, || None);
            }
            let Some(cell) = self.kept.get_mut(slot) else { continue };
            match cell {
                Some(kept) if kept.thing == entry.thing => {
                    let input = entry.facts.input.is_some();
                    let touched = std::mem::take(&mut kept.touched);
                    if kept.input != input
                        || (!same
                            && !mark.is_some_and(|mark| match &kept.resolved {
                                Some(_) if tracked && !touched => true,
                                Some(reads) => {
                                    program.resolved_reads_unchanged_since(entry.thing, reads, mark)
                                }
                                None => program.unchanged_leaves_since(entry.thing, &kept.leaves, mark),
                            }))
                    {
                        kept.leaves.clear();
                        kept.read = read(program, &geometry, entry.thing, &kept.lines, &mut kept.leaves);
                        program.retain_read_leaves(entry.thing, &mut kept.leaves);
                        kept.resolved = program.resolve_read_leaves(entry.thing, &kept.leaves);
                        kept.input = input;
                        kept.read_walk = walk;
                    }
                    kept.listed = walk;
                }
                _ => {
                    // The slot's last thing left the layout tree.
                    gone.extend(cell.take().and_then(|kept| kept.sent));
                    let lines = lines(program, entry.thing);
                    let mut leaves = Vec::new();
                    let read = read(program, &geometry, entry.thing, &lines, &mut leaves);
                    program.retain_read_leaves(entry.thing, &mut leaves);
                    *cell = Some(Kept {
                        thing: entry.thing,
                        listed: walk,
                        noded: 0,
                        lines,
                        read,
                        resolved: program.resolve_read_leaves(entry.thing, &leaves),
                        leaves,
                        input: entry.facts.input.is_some(),
                        sent: None,
                        sent_facts: None,
                        read_walk: walk,
                        touched: false,
                    });
                }
            }
        }

        // A1: which things are nodes. Invisible and hidden things hold
        // none; with a modal shown, the most recently mounted one holds
        // them all; under a presentational node only focusable things are
        // nodes.
        let kept = &self.kept;
        let read_of =
            |entry: &Entry| kept.get(entry.node as usize).and_then(Option::as_ref).map(|kept| &kept.read);
        let modal = entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                entry.facts.shown
                    && !program.navigation_covered(entry.thing)
                    && read_of(entry).is_some_and(|read| read.modal)
            })
            .max_by_key(|(_, entry)| entry.thing)
            .map(|(index, _)| index);
        self.places.clear();
        for (index, entry) in entries.iter().enumerate() {
            let parent = entry.parent.and_then(|p| self.places.get(p).copied());
            let Some(read) = read_of(entry) else {
                self.places.push(Place::default());
                continue;
            };
            let hidden = read.hidden || parent.is_some_and(|p| p.hidden);
            let shown = entry.facts.shown && !hidden && !program.navigation_covered(entry.thing);
            let inside = modal.is_none_or(|m| m == index) || parent.is_some_and(|p| p.inside);
            let under = parent.is_some_and(|p| p.presentational);
            let role = role(read, &entry.facts);
            let node = shown && inside && role.is_some() && (!under || entry.facts.can_focus());
            let presentational =
                under || (node && role.is_some_and(|r| PRESENTATIONAL.contains(&r.as_str())));
            self.places.push(Place { shown, hidden, inside, presentational, node, order: read.order });
        }

        // Siblings in reading order.
        self.sorted.kids.clear();
        self.sorted.ranges.clear();
        for index in 0..entries.len() {
            let children = pipeline.children_of(index);
            let sorted = reading_ordered(children, &self.places).then(|| {
                #[cfg(test)]
                COPIED_SIBLINGS.with(|copied| copied.set(copied.get() + children.len()));
                let from = self.sorted.kids.len();
                self.sorted.kids.extend_from_slice(children);
                let to = self.sorted.kids.len();
                if let Some(siblings) = self.sorted.kids.get_mut(from..to) {
                    by_reading_order(siblings, &self.places);
                }
                (from, to)
            });
            self.sorted.ranges.push(sorted);
        }
        let mut roots: Vec<usize> =
            entries.iter().enumerate().filter(|(_, e)| e.parent.is_none()).map(|(i, _)| i).collect();
        by_reading_order(&mut roots, &self.places);

        // The nodes in reading pre-order: a thing that is no node gives its
        // children to its parent's node.
        self.built.clear();
        let mut root_count = 0u32;
        let mut stack: Vec<(usize, Option<usize>)> = roots.iter().rev().map(|&r| (r, None)).collect();
        while let Some((index, parent)) = stack.pop() {
            let Some(place) = self.places.get(index).copied() else { continue };
            if !place.shown {
                continue;
            }
            let mut holder = parent;
            if place.node
                && let Some(entry) = entries.get(index)
                && let Some(id) = program.identity(entry.thing)
            {
                let counter = match parent.and_then(|p| self.built.get_mut(p)) {
                    Some(p) => &mut p.children,
                    None => &mut root_count,
                };
                let at = *counter;
                *counter += 1;
                self.built.push(Built { entry: index, id, parent, index: at, children: 0 });
                holder = Some(self.built.len() - 1);
            }
            stack.extend(self.sorted.children(pipeline, index).iter().rev().map(|&c| (c, holder)));
        }

        // What only nodes read.
        for built in &self.built {
            let Some(entry) = entries.get(built.entry) else { continue };
            if let Some(Some(kept)) = self.kept.get_mut(entry.node as usize) {
                kept.noded = walk;
                if kept.read.detail.is_none() {
                    let input = entry.facts.input.is_some();
                    let detail =
                        detail(program, &geometry, entry.thing, &kept.lines, input, &mut kept.leaves);
                    program.retain_read_leaves(entry.thing, &mut kept.leaves);
                    kept.resolved = program.resolve_read_leaves(entry.thing, &kept.leaves);
                    kept.read.detail = Some(Box::new(detail));
                    kept.read_walk = walk;
                }
            }
        }
        // The walk reads nothing after this: a leaf unchanged since the mark
        // reads what this walk read.
        self.mark = program.mark();

        // Each node's fields; a node that differs from the shell's is sent.
        let mut changed: Vec<(usize, Sent)> = Vec::new();
        for (at, built) in self.built.iter().enumerate() {
            let Some(entry) = entries.get(built.entry) else { continue };
            let Some(Some(kept)) = self.kept.get(entry.node as usize) else { continue };
            let read = &kept.read;
            let Some(detail) = read.detail.as_deref() else { continue };
            let role = match role(read, &entry.facts) {
                Some(Role::Written(role)) => Shared::Leaf(role.clone()),
                Some(Role::Derived(role)) => Shared::Fixed(role),
                None => continue,
            };
            let bounds = pipeline
                .painted_bounds(entry.thing, entry.node)
                .map_or(Rect::new(0.0, 0.0, 0.0, 0.0), |r| device(r, density));
            // A node made from the same reads, facts, place and bounds as
            // the one sent is that node, unless its name may come from its
            // subtree's text: a label that gives a name comes first (A4).
            let parent = built.parent.and_then(|p| self.built.get(p)).map(|p| &p.id);
            let named =
                !CONTENT_NAMED.contains(&role.as_str()) || read.label.as_ref().is_some_and(|l| gives(l));
            if kept.read_walk != walk
                && named
                && kept.sent_facts.as_ref() == Some(&entry.facts)
                && kept.sent.as_ref().is_some_and(|sent| {
                    sent.id == built.id
                        && sent.parent.as_ref() == parent
                        && sent.index == built.index
                        && sent.bounds == bounds
                })
            {
                continue;
            }
            #[cfg(test)]
            NODE_BUILDS.with(|builds| builds.set(builds.get() + 1));
            let input = entry.facts.input.as_ref();
            // A4: the first source that gives a name. An input that only
            // displays is static text named by its value.
            let own = match input {
                Some(_) => detail.input_value.as_ref(),
                None => Some(&read.text),
            };
            let content = CONTENT_NAMED.contains(&role.as_str()) && {
                subtree_text(
                    built.entry,
                    entries,
                    &self.places,
                    pipeline,
                    &self.sorted,
                    &self.kept,
                    &mut self.name,
                );
                gives(&self.name)
            };
            let name = match name_source(
                role.as_str(),
                read.label.as_ref(),
                own,
                if content { &self.name } else { "" },
                detail.placeholder.as_ref(),
            ) {
                NameSource::Label(label) => Shared::Leaf(label.clone()),
                NameSource::Content => match kept.sent.as_ref().map(|sent| &sent.name) {
                    Some(name) if name.as_str() == self.name => name.clone(),
                    _ => Shared::Leaf(Rc::from(self.name.as_str())),
                },
                NameSource::Own(own) => Shared::Leaf(own.clone()),
                NameSource::Placeholder(placeholder) => Shared::Leaf(placeholder.clone()),
                NameSource::None => Shared::Fixed(""),
            };
            let protected = input.is_some_and(|input| input.secure);
            let value = match (protected, &detail.value) {
                // A secure-entry input's node carries no value (09 §5.9 item 4).
                (true, _) => None,
                (false, Some(value)) => Some(Shared::Leaf(value.clone())),
                (false, None) => detail.input_value.clone().map(Shared::Leaf),
            };
            let activatable =
                INTERACTIVE.contains(&role.as_str()) || entry.facts.can_focus() || kept.lines.click;
            let sent = Sent {
                id: built.id.clone(),
                parent: built.parent.and_then(|p| self.built.get(p)).map(|p| p.id.clone()),
                index: built.index,
                role,
                name,
                description: detail.description.clone().map_or(Shared::Fixed(""), Shared::Leaf),
                value,
                states: states(detail, &entry.facts),
                actions: if activatable { ACTIVATE } else { NO_ACTIONS },
                bounds,
                protected,
            };
            let differs = kept.sent.as_ref() != Some(&sent);
            if let Some(Some(kept)) = self.kept.get_mut(entry.node as usize) {
                kept.sent_facts = Some(entry.facts.clone());
            }
            if differs {
                changed.push((at, sent));
            }
        }
        // The nodes to add, with what they were made from.
        let mut add: Vec<(Sent, SemanticsNode)> = Vec::new();
        let mut update = Vec::new();
        for (at, sent) in changed {
            let Some(entry) = self.built.get(at).and_then(|b| entries.get(b.entry)) else { continue };
            let Some(Some(kept)) = self.kept.get_mut(entry.node as usize) else { continue };
            let node = sent.node();
            match kept.sent.replace(sent.clone()) {
                Some(old) if old.id == sent.id => update.push(node),
                // Renamed: the old id leaves the tree and the new one comes.
                Some(old) => {
                    gone.push(old);
                    add.push((sent, node));
                }
                None => add.push((sent, node)),
            }
        }

        // Things that left the listing or stopped being nodes.
        for cell in &mut self.kept {
            if cell.as_ref().is_none_or(|kept| kept.listed != walk) {
                gone.extend(cell.take().and_then(|kept| kept.sent));
            } else if let Some(kept) = cell
                && kept.noded != walk
            {
                gone.extend(kept.sent.take());
            }
        }
        // A node id that left with one thing and came with another, as a
        // remounted copy does, is the same node.
        if !gone.is_empty() && !add.is_empty() {
            let mut by_id: BTreeMap<Rc<str>, usize> =
                gone.iter().enumerate().map(|(i, sent)| (sent.id.clone(), i)).collect();
            let mut back = vec![false; gone.len()];
            add.retain(|(sent, node)| {
                let Some(i) = by_id.remove(&sent.id) else { return true };
                if let Some(flag) = back.get_mut(i) {
                    *flag = true;
                }
                if gone.get(i) != Some(sent) {
                    update.push(node.clone());
                }
                false
            });
            let mut back = back.into_iter();
            gone.retain(|_| !back.next().unwrap_or(false));
        }
        // Nodes under a removed node count as removed (09 §5.9 item 2).
        let removed: BTreeSet<&str> = gone.iter().map(|sent| &*sent.id).collect();
        let mut remove: Vec<String> = gone
            .iter()
            .filter(|sent| !sent.parent.as_deref().is_some_and(|p| removed.contains(p)))
            .map(|sent| sent.id.to_string())
            .collect();

        let mut added: Vec<SemanticsNode> = add.into_iter().map(|(_, node)| node).collect();
        let mut links = BTreeMap::new();
        self.link_targets.clear();
        for built in &self.built {
            let Some(entry) = entries.get(built.entry) else { continue };
            if !entry.facts.shown || program.navigation_covered(entry.thing) {
                continue;
            }
            let Some(ranges) = pipeline.links.get(&entry.thing) else { continue };
            let Some(paragraph) = pipeline.measurer.as_ref().and_then(|m| m.paragraph(entry.node)) else {
                continue;
            };
            let mut position = 0u32;
            for link in ranges {
                let Some(bounds) = super::links::bounds(pipeline, entry.thing, link) else { continue };
                let id = format!("{}::text-link[{}]", built.id, link.index);
                let start = paragraph.grapheme_offset(link.start);
                let end = paragraph.grapheme_offset(link.end);
                let node = SemanticsNode {
                    id: id.clone(),
                    parent: Some(built.id.to_string()),
                    index: built.children.saturating_add(position),
                    role: "link".into(),
                    name: paragraph.text().get(start..end).unwrap_or_default().into(),
                    description: String::new(),
                    value: None,
                    states: if entry.facts.active {
                        Vec::new()
                    } else {
                        vec![("disabled".into(), "true".into())]
                    },
                    relations: Vec::new(),
                    actions: if entry.facts.active { vec!["activate".into()] } else { Vec::new() },
                    bounds: device(bounds, density),
                    live: None,
                    protected: false,
                };
                match self.link_nodes.get(&id) {
                    None => added.push(node.clone()),
                    Some(old) if old != &node => update.push(node.clone()),
                    _ => {}
                }
                self.link_targets.insert(id.clone(), (entry.thing, link.index));
                links.insert(id, node);
                position = position.saturating_add(1);
            }
        }
        for (id, node) in &self.link_nodes {
            if !links.contains_key(id) && !node.parent.as_ref().is_some_and(|p| removed.contains(p.as_str()))
            {
                remove.push(id.clone());
            }
        }
        self.link_nodes = links;
        let focus = focused_run
            .and_then(|target| {
                self.link_targets.iter().find(|(_, t)| **t == target).map(|(id, _)| id.clone())
            })
            .or_else(|| {
                focused
                    .and_then(|thing| {
                        self.built.iter().find(|b| entries.get(b.entry).is_some_and(|e| e.thing == thing))
                    })
                    .map(|built| built.id.to_string())
            });
        if added.is_empty() && update.is_empty() && remove.is_empty() && focus == self.focus {
            return None;
        }
        self.focus = focus.clone();
        Some(SemanticsDiff { add: added, update, remove, focus, announcements: Vec::new() })
    }
}
