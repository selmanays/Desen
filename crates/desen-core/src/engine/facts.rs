//! What input routing needs to know about each thing (spec 06 §4–§7,
//! schema/03): resolved leaves read with the layout input, and the
//! effective values derived from them along the tree.

use std::rc::Rc;

use crate::interaction::focus::{Entry, FocusScope, Navigation, Restore};
use crate::interaction::pointer::PanDrag;
use crate::interaction::scroll::ScrollAxis;
use crate::interaction::text_edit::{Case, InputKind};
use crate::leaf;
use crate::runtime::BindSource;
use crate::text::paragraph::ParagraphKind;
use crate::value::Value;

use super::scene::ThingId;
use super::style::Leaves;

/// A text input's rows (schema/03 I1–I9).
#[derive(Debug, Clone, PartialEq)]
pub struct InputFacts {
    pub kind: InputKind,
    /// `input.editable`.
    pub editable: bool,
    /// `input.readonly`.
    pub readonly: bool,
    /// The resolved `manipulation.editable` (its effective value is the AND
    /// along the ancestors, derived later).
    pub manipulation_editable: bool,
    /// `input.secure-entry`.
    pub secure: bool,
    /// `input.formatting.case`.
    pub case: Option<Case>,
    /// `input.formatting.max-length` in graphemes.
    pub max_length: Option<u32>,
    /// `input.keyboard-type`.
    pub keyboard_type: Rc<str>,
    /// `input.autocomplete`.
    pub autocomplete: Option<Rc<str>>,
    /// `input.caret.width` in px.
    pub caret_width: f64,
}

/// A scroller's rows (schema/03 S1–S8, S12).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollFacts {
    pub axis: ScrollAxis,
    pub zoom_min: f64,
    pub zoom_max: f64,
    /// `scroll.zoom.origin: center`.
    pub zoom_origin_center: bool,
    /// `scroll.pan.bounds: unbounded`.
    pub unbounded: bool,
    /// `scroll.overscroll.chain`.
    pub chain: bool,
    /// `scroll.pan.drag`.
    pub pan: PanDrag,
    /// `scroll.scrollbar.thickness`.
    pub thickness: f64,
    /// `scroll.scrollbar.visibility` is not `hidden`.
    pub bars: bool,
    /// Where `scroll.offset` and `scroll.zoom.value` come from.
    pub sources: ScrollSources,
}

/// Where a scroller's `scroll.offset` and `scroll.zoom.value` take their
/// values from (schema/00 §9.2). A one-way offset drops the user's
/// scrolls (S4) and is never corrected by anchoring (S13 item 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrollSources {
    pub offset: BindSource,
    pub zoom: BindSource,
}

impl ScrollSources {
    pub fn offset_one_way(&self) -> bool {
        self.offset == BindSource::OneWay
    }

    pub fn zoom_one_way(&self) -> bool {
        self.zoom == BindSource::OneWay
    }
}

/// The resolved rows input routing reads, and the effective values.
#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    /// The resolved `existence.enabled`.
    pub enabled: bool,
    /// The resolved `interaction.focus.focusable`; `None` is `auto`.
    pub focusable: Option<bool>,
    /// `interaction.focus.focus-order`.
    pub focus_order: f64,
    pub autofocus: bool,
    pub focused: Option<bool>,
    pub focus_scope: Option<FocusScope<ThingId>>,
    /// `content.text.selection.enabled`.
    pub selectable: bool,
    /// The native M3 selected readout, independent of enabled state.
    pub item_selected: bool,
    pub input: Option<InputFacts>,
    pub scroll: Option<ScrollFacts>,
    /// The axes reported by `manipulation.movable` (M1).
    pub movable: Option<ScrollAxis>,
    /// The axes offered by edge and corner resize zones (M1).
    pub resizable: Option<ScrollAxis>,
    pub draggable: bool,
    pub reorderable: bool,
    /// Authored pointer hit widths, in physical screen px; none creates no zones.
    pub resize_hit_size: Option<f64>,
    /// Corner rotation zones explicitly enabled by the design.
    pub rotatable: bool,
    pub rotate_hit_size: Option<f64>,
    pub rotate_hit_offset: f64,
    /// Effective `existence.visible` (E1): it and every ancestor resolve
    /// to visible.
    pub shown: bool,
    /// Effective `existence.enabled` (E2).
    pub active: bool,
    /// Effective `manipulation.editable`.
    pub editable_subtree: bool,
}

fn boolean(value: &Value, default: bool) -> bool {
    match value {
        Value::Boolean(b) => *b,
        _ => default,
    }
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(x) if x.is_finite() => Some(*x),
        _ => None,
    }
}

fn symbol(value: &Value) -> Option<&str> {
    match value {
        Value::Symbol(name) => Some(name),
        _ => None,
    }
}

/// The resolved `manipulation.editable` (M1).
pub fn manipulation_editable(leaves: &mut dyn Leaves) -> bool {
    boolean(&leaves.leaf(leaf!("manipulation.editable")), true)
}

/// A text input's rows (I1–I9) when `kind` is an input; `manipulation` is
/// its resolved `manipulation.editable`.
pub fn input(leaves: &mut dyn Leaves, kind: ParagraphKind, manipulation: bool) -> Option<InputFacts> {
    kind.is_input().then(|| InputFacts {
        kind: if kind == ParagraphKind::MultilineInput { InputKind::Multiline } else { InputKind::Line },
        editable: boolean(&leaves.leaf(leaf!("input.editable")), true),
        readonly: boolean(&leaves.leaf(leaf!("input.readonly")), false),
        manipulation_editable: manipulation,
        secure: boolean(&leaves.leaf(leaf!("input.secure-entry")), false),
        case: match symbol(&leaves.leaf(leaf!("input.formatting.case"))) {
            Some("upper") => Some(Case::Upper),
            Some("lower") => Some(Case::Lower),
            _ => None,
        },
        max_length: number(&leaves.leaf(leaf!("input.formatting.max-length")))
            .map(|n| if n >= f64::from(u32::MAX) { u32::MAX } else { n.max(0.0).floor() as u32 }),
        keyboard_type: match leaves.leaf(leaf!("input.keyboard-type")) {
            Value::Symbol(name) => name,
            _ => Rc::from("default"),
        },
        autocomplete: match leaves.leaf(leaf!("input.autocomplete")) {
            Value::Symbol(name) => Some(name),
            _ => None,
        },
        caret_width: number(&leaves.leaf(leaf!("input.caret.width"))).unwrap_or(2.0).max(0.0),
    })
}

/// Reads a thing's facts; `kind` is what it shows (I1) and `scroller` the
/// sources of its scroll bind leaves when `scroll.scrollable` is true. The
/// effective values start as the resolved ones; `derive` folds in the
/// ancestors.
pub fn read(
    leaves: &mut dyn Leaves,
    kind: ParagraphKind,
    scroller: Option<ScrollSources>,
    visible: bool,
) -> Facts {
    read_layer(leaves, kind, scroller, visible, None)
}

pub(super) fn read_layer(
    leaves: &mut dyn Leaves,
    kind: ParagraphKind,
    scroller: Option<ScrollSources>,
    visible: bool,
    overlay_default: Option<bool>,
) -> Facts {
    let enabled = boolean(&leaves.leaf(leaf!("existence.enabled")), true);
    let focusable = match leaves.leaf(leaf!("interaction.focus.focusable")) {
        Value::Boolean(b) => Some(b),
        _ => None,
    };
    let manipulation_editable = manipulation_editable(leaves);
    let input = input(leaves, kind, manipulation_editable);
    let scroll = scroller.map(|sources| {
        let pan = match leaves.leaf(leaf!("scroll.pan.drag")) {
            Value::List(items) => PanDrag {
                primary: items.iter().any(|v| symbol(v) == Some("primary")),
                middle: items.iter().any(|v| symbol(v) == Some("middle")),
                space: items.iter().any(|v| symbol(v) == Some("space")),
            },
            _ => PanDrag::default(),
        };
        ScrollFacts {
            axis: match symbol(&leaves.leaf(leaf!("scroll.axis"))) {
                Some("horizontal") => ScrollAxis::Horizontal,
                Some("both") => ScrollAxis::Both,
                _ => ScrollAxis::Vertical,
            },
            zoom_min: number(&leaves.leaf(leaf!("scroll.zoom.min"))).unwrap_or(1.0),
            zoom_max: number(&leaves.leaf(leaf!("scroll.zoom.max"))).unwrap_or(1.0),
            zoom_origin_center: symbol(&leaves.leaf(leaf!("scroll.zoom.origin"))) == Some("center"),
            unbounded: symbol(&leaves.leaf(leaf!("scroll.pan.bounds"))) == Some("unbounded"),
            chain: boolean(&leaves.leaf(leaf!("scroll.overscroll.chain")), true),
            pan,
            thickness: number(&leaves.leaf(leaf!("scroll.scrollbar.thickness"))).unwrap_or(6.0).max(0.0),
            bars: symbol(&leaves.leaf(leaf!("scroll.scrollbar.visibility"))) != Some("hidden"),
            sources,
        }
    });
    Facts {
        enabled,
        focusable,
        focus_order: number(&leaves.leaf(leaf!("interaction.focus.focus-order"))).unwrap_or(0.0),
        autofocus: boolean(&leaves.leaf(leaf!("interaction.focus.autofocus")), false),
        focused: {
            let value = leaves.leaf(leaf!("interaction.focus.focused"));
            match (leaves.bind_source(leaf!("interaction.focus.focused")), value) {
                (BindSource::Uncontrolled, _) => None,
                (_, Value::Boolean(value)) => Some(value),
                _ => None,
            }
        },
        focus_scope: focus_scope(leaves, overlay_default),
        selectable: boolean(&leaves.leaf(leaf!("content.text.selection.enabled")), false),
        item_selected: boolean(&leaves.leaf(leaf!("manipulation.selectable")), false) && leaves.selected(),
        input,
        scroll,
        movable: match symbol(&leaves.leaf(leaf!("manipulation.movable.axis"))) {
            Some("horizontal") => Some(ScrollAxis::Horizontal),
            Some("vertical") => Some(ScrollAxis::Vertical),
            Some("both") => Some(ScrollAxis::Both),
            _ => None,
        },
        resizable: match symbol(&leaves.leaf(leaf!("manipulation.resizable.axis"))) {
            Some("horizontal") => Some(ScrollAxis::Horizontal),
            Some("vertical") => Some(ScrollAxis::Vertical),
            Some("both") => Some(ScrollAxis::Both),
            _ => None,
        },
        draggable: matches!(leaves.leaf(leaf!("manipulation.draggable.effect")),Value::Symbol(effect) if matches!(&*effect,"move"|"copy"|"link")),
        reorderable: matches!(leaves.leaf(leaf!("manipulation.reorderable.scope")),Value::Symbol(scope) if matches!(&*scope,"within"|"across")),
        rotatable: boolean(&leaves.leaf(leaf!("manipulation.rotatable.enabled")), false),
        resize_hit_size: number(&leaves.leaf(leaf!("manipulation.resizable.hit-size")))
            .filter(|n| n.is_finite() && *n > 0.0),
        rotate_hit_size: number(&leaves.leaf(leaf!("manipulation.rotatable.hit-size")))
            .filter(|n| n.is_finite() && *n > 0.0),
        rotate_hit_offset: number(&leaves.leaf(leaf!("manipulation.rotatable.hit-offset")))
            .filter(|n| n.is_finite() && *n >= 0.0)
            .unwrap_or(0.0),
        shown: visible,
        active: enabled,
        editable_subtree: manipulation_editable,
    }
}

fn focus_scope(leaves: &mut dyn Leaves, overlay_default: Option<bool>) -> Option<FocusScope<ThingId>> {
    let written_trap = boolean(&leaves.leaf(leaf!("interaction.focus.focus-scope.trap")), false);
    let trap = overlay_default == Some(true) || written_trap;
    let navigation = match symbol(&leaves.leaf(leaf!("interaction.focus.focus-scope.navigation"))) {
        Some("horizontal-arrows") => Some(Navigation::HorizontalArrows),
        Some("vertical-arrows") => Some(Navigation::VerticalArrows),
        Some("arrows") => Some(Navigation::Arrows),
        Some("grid") => Some(Navigation::Grid),
        _ => None,
    };
    let typeahead = boolean(&leaves.leaf(leaf!("interaction.focus.focus-scope.typeahead")), false);
    let entry = match symbol(&leaves.leaf(leaf!("interaction.focus.focus-scope.entry"))) {
        Some("last") => Entry::Last,
        Some("selected") => Entry::Selected,
        Some("last-focused") => Entry::LastFocused,
        _ => Entry::First,
    };
    let restore = match leaves.leaf(leaf!("interaction.focus.focus-scope.restore")) {
        Value::Symbol(name) if &*name == "skip" => Restore::Skip,
        Value::Thing(thing) => leaves.thing_id(thing).map_or(Restore::Skip, Restore::Thing),
        _ => Restore::Previous,
    };
    (overlay_default.is_some()
        || trap
        || navigation.is_some()
        || typeahead
        || entry != Entry::First
        || restore != Restore::Previous)
        .then(|| FocusScope {
            trap,
            navigation,
            wrap: boolean(&leaves.leaf(leaf!("interaction.focus.focus-scope.wrap")), false),
            typeahead,
            entry,
            restore,
        })
}

impl Facts {
    /// Folds the parent's effective values in (E1, E2, M1).
    pub fn derive(&mut self, parent: Option<&Facts>) {
        if let Some(parent) = parent {
            self.shown &= parent.shown;
            self.active &= parent.active;
            self.editable_subtree &= parent.editable_subtree;
        }
    }

    /// The effective `interaction.focus.focusable` (schema/03 row, 06
    /// §7.1): `auto` is true for an editable text input; never for a
    /// disabled or invisible thing.
    pub fn can_focus(&self) -> bool {
        let wanted = self.focusable.unwrap_or_else(|| self.input.as_ref().is_some_and(|i| i.editable));
        wanted && self.shown && self.active
    }
}
