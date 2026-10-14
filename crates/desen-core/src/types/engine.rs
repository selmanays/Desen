//! The `desen::` engine types of spec 05 §4.
//!
//! Engine record types are structural (05 §4 item 2). The types defined in
//! other chapters (schema/01–02, 08, 10, schema/00) are registered by the
//! modules that own those chapters through `EngineTypes::insert`.

use std::collections::BTreeMap;
use std::rc::Rc;

use super::{NamedType, Type, TypeEnv, TypeName};

/// The registry of engine types, keyed by bare name (`Point`).
#[derive(Debug, Clone)]
pub struct EngineTypes {
    types: Rc<BTreeMap<Rc<str>, NamedType>>,
}

impl EngineTypes {
    /// About how many heap bytes the types hold, the shared table once
    /// across the calls that share `seen`.
    pub(crate) fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        if !seen.insert(Rc::as_ptr(&self.types) as *const u8 as usize) {
            return 0;
        }
        let entry = std::mem::size_of::<(Rc<str>, NamedType)>();
        2 * std::mem::size_of::<usize>()
            + self
                .types
                .iter()
                .map(|(name, named)| {
                    entry
                        + if seen.insert(name.as_ptr() as usize) {
                            2 * std::mem::size_of::<usize>() + name.len()
                        } else {
                            0
                        }
                        + named.heap_bytes(seen)
                })
                .sum::<usize>()
    }
}

fn field(name: &str, ty: Type) -> (Rc<str>, Type) {
    (name.into(), ty)
}

fn opt(ty: Type) -> Type {
    Type::optional(ty)
}

fn syms(members: &[&str]) -> Type {
    Type::symbols(members.iter().copied())
}

fn engine(name: &str) -> Type {
    Type::Named(TypeName::engine(name))
}

impl EngineTypes {
    /// The engine types listed in 05 §4 itself.
    pub fn new() -> Self {
        let mut types = EngineTypes { types: Rc::new(BTreeMap::new()) };
        let number = || Type::Number;
        types.insert("Point", Type::record([field("x", number()), field("y", number())]));
        types.insert("Size", Type::record([field("width", number()), field("height", number())]));
        types.insert(
            "Rect",
            Type::record([
                field("x", number()),
                field("y", number()),
                field("width", number()),
                field("height", number()),
            ]),
        );
        types.insert("Space", syms(&["screen", "viewport", "world", "local"]));
        types.insert("SpaceRef", union_or_panic_free(vec![engine("Space"), Type::Thing]));
        types.insert("Flex", Type::Flex);
        types.insert("Track", union_or_panic_free(vec![Type::Length, syms(&["fit"]), Type::Flex]));

        types.insert(
            "Modifiers",
            Type::record([
                field("shift", Type::Boolean),
                field("alt", Type::Boolean),
                field("ctrl", Type::Boolean),
                field("cmd", Type::Boolean),
                field("mod", Type::Boolean),
            ]),
        );
        types.insert("PointerButton", syms(&["primary", "secondary", "middle", "back", "forward"]));
        types.insert("PointerType", syms(&["mouse", "pen", "touch", "keyboard", "assistive"]));
        types.insert("Modality", syms(&["pointer", "touch", "keyboard"]));
        types.insert(
            "ResizeZone",
            syms(&["top", "bottom", "left", "right", "top-left", "top-right", "bottom-left", "bottom-right"]),
        );
        types.insert("SwipeDirection", syms(&["up", "down", "left", "right"]));
        types.insert("DropKind", syms(&["files", "plain-text", "payload"]));
        types.insert(
            "Cursor",
            syms(&[
                "auto",
                "default",
                "pointer",
                "i-beam",
                "vertical-i-beam",
                "crosshair",
                "move",
                "grab",
                "grabbing",
                "not-allowed",
                "wait",
                "progress",
                "help",
                "context-menu",
                "copy",
                "alias",
                "zoom-in",
                "zoom-out",
                "resize-horizontal",
                "resize-vertical",
                "resize-diagonal-down",
                "resize-diagonal-up",
                "resize-column",
                "resize-row",
                "rotate",
                "hidden",
                "custom",
            ]),
        );
        types.insert(
            "Role",
            syms(&[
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
                "item-list",
                "listitem",
                "menu",
                "menubar",
                "menuitem",
                "menuitemcheckbox",
                "menuitemradio",
                "tablist",
                "tab",
                "tabpanel",
                "toolbar",
                "tooltip",
                "dialog",
                "alertdialog",
                "alert",
                "status",
                "log",
                "timer",
                "marquee",
                "progressbar",
                "meter",
                "separator",
                "heading",
                "paragraph",
                "img",
                "figure",
                "table",
                "row",
                "rowgroup",
                "cell",
                "columnheader",
                "rowheader",
                "grid",
                "gridcell",
                "tree",
                "treeitem",
                "treegrid",
                "group",
                "radiogroup",
                "region",
                "navigation",
                "main",
                "banner",
                "contentinfo",
                "complementary",
                "form",
                "search",
                "article",
                "document",
                "feed",
                "note",
                "math",
                "code",
                "application",
                "scrollbar",
            ]),
        );
        types.insert("HasPopup", syms(&["menu", "listbox", "tree", "grid", "dialog"]));

        types.insert(
            "Easing",
            union_or_panic_free(vec![
                syms(&[
                    "linear",
                    "ease",
                    "ease-in",
                    "ease-out",
                    "ease-in-out",
                    "step-start",
                    "step-end",
                    "spring",
                ]),
                Type::record([
                    field("x1", number()),
                    field("y1", number()),
                    field("x2", number()),
                    field("y2", number()),
                ]),
            ]),
        );
        types.insert("PathMap", Type::map(Type::Any));
        types.insert(
            "Keyframe",
            Type::record([
                field("at", number()),
                field("values", engine("PathMap")),
                field("easing", opt(engine("Easing"))),
            ]),
        );

        types.insert("LoadStatus", syms(&["empty", "loading", "ready", "error"]));
        types.insert("HandleStatus", syms(&["pending", "streaming", "success", "error", "cancelled"]));
        types.insert(
            "Error",
            Type::record([
                field("kind", Type::Symbol),
                field("message", Type::Text),
                field("code", opt(number())),
            ]),
        );
        types.insert("Permission", syms(&["granted", "denied", "prompt", "unsupported"]));
        types.insert(
            "TimeParts",
            Type::record([
                field("year", number()),
                field("month", number()),
                field("day", number()),
                field("hour", number()),
                field("minute", number()),
                field("second", number()),
                field("millisecond", number()),
                field("weekday", number()),
            ]),
        );
        types.insert("Environment", environment());
        types
    }

    /// Registers (or replaces) an engine type.
    pub fn insert(&mut self, name: &str, definition: Type) {
        self.insert_keyed(name, None, definition);
    }

    /// Registers (or replaces) an engine type declared with `key f`.
    pub fn insert_keyed(&mut self, name: &str, key: Option<Rc<str>>, definition: Type) {
        let type_name = TypeName::engine(name);
        Rc::make_mut(&mut self.types).insert(name.into(), NamedType { name: type_name, key, definition });
    }

    pub fn get(&self, name: &str) -> Option<&NamedType> {
        self.types.get(name)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.types.keys().map(|name| &**name)
    }
}

impl Default for EngineTypes {
    fn default() -> Self {
        EngineTypes::new()
    }
}

impl TypeEnv for EngineTypes {
    fn named(&self, name: &TypeName) -> Option<&NamedType> {
        if name.is_engine() { self.types.get(&name.name) } else { None }
    }
}

/// Builds a union from members this module knows to be kind-disjoint; an
/// impossible failure degrades to `any` instead of panicking.
fn union_or_panic_free(members: Vec<Type>) -> Type {
    Type::union(members).unwrap_or(Type::Any)
}

fn environment() -> Type {
    let opt_bool = || opt(Type::Boolean);
    let insets = Type::record([
        field("top", Type::Number),
        field("right", Type::Number),
        field("bottom", Type::Number),
        field("left", Type::Number),
    ]);
    Type::record([
        field(
            "viewport",
            opt(Type::record([
                field("width", Type::Number),
                field("height", Type::Number),
                field("safe-area", opt(insets)),
            ])),
        ),
        field("density", opt(Type::Number)),
        field("pointer", opt(syms(&["coarse", "fine", "no-pointer"]))),
        field(
            "input",
            opt(Type::record([
                field("touch", opt_bool()),
                field("hover", opt_bool()),
                field("keyboard", opt_bool()),
                field("modality", opt(engine("Modality"))),
            ])),
        ),
        field(
            "platform",
            opt(Type::record([
                field("os", opt(syms(&["macos", "windows", "linux", "ios", "android", "other"]))),
                field("shell", opt(syms(&["web", "native"]))),
            ])),
        ),
        field(
            "preference",
            opt(Type::record([
                field("color-scheme", opt(syms(&["light", "dark"]))),
                field("locale", opt(Type::Symbol)),
                field("direction", opt(syms(&["ltr", "rtl"]))),
                field("time-zone", opt(Type::Text)),
                field("reduced-motion", opt_bool()),
                field("reduced-transparency", opt_bool()),
                field("contrast", opt(syms(&["standard", "more"]))),
                field("text-scale", opt(Type::Number)),
            ])),
        ),
        field("window", opt(Type::record([field("focused", opt_bool()), field("fullscreen", opt_bool())]))),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::assignable;

    #[test]
    fn point_literals_are_points() {
        let types = EngineTypes::new();
        let literal = Type::record([field("x", Type::Number), field("y", Type::Number)]);
        assert!(assignable(&literal, &engine("Point"), &types));
        assert!(assignable(&engine("Rect"), &engine("Point"), &types));
    }

    #[test]
    fn space_refs_accept_spaces_and_things() {
        let types = EngineTypes::new();
        assert!(assignable(&syms(&["viewport"]), &engine("SpaceRef"), &types));
        assert!(assignable(&Type::Thing, &engine("SpaceRef"), &types));
        assert!(!assignable(&opt(Type::Thing), &engine("SpaceRef"), &types));
    }

    #[test]
    fn every_listed_engine_type_is_registered() {
        let types = EngineTypes::new();
        for name in ["Point", "Rect", "Cursor", "Role", "Environment", "Error", "HandleStatus", "Keyframe"] {
            assert!(types.get(name).is_some(), "{name}");
        }
    }
}
