//! `data.schema`: the ontology as engine data (spec schema/00).
//!
//! The table is generated from the domain files in `docs/language/schema` by
//! `tools/gen_schema.py`; the docs are the single source and a generator check
//! keeps them in sync. Type-like columns (`type`, `default`, `range`, argument
//! types and defaults, `payload`, `options`, `syntax`) keep their source text;
//! later stages parse them with the Desen parser.

#[rustfmt::skip]
mod table;

#[cfg(test)]
mod lint;
#[cfg(test)]
mod tests;

use table::{BY_NAME, ENTRIES, PATHS, SORT_KEYS};

/// The class of an entry (schema/00 §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Class {
    Leaf,
    Group,
    Alias,
    ModeGroup,
    Alternative,
    Readout,
    Handler,
    Declaration,
    Construct,
    Value,
    Function,
    Request,
}

impl Class {
    /// The symbol `SchemaEntry.class` reads as.
    pub fn as_str(self) -> &'static str {
        match self {
            Class::Leaf => "leaf",
            Class::Group => "group",
            Class::Alias => "alias",
            Class::ModeGroup => "mode-group",
            Class::Alternative => "alternative",
            Class::Readout => "readout",
            Class::Handler => "handler",
            Class::Declaration => "declaration",
            Class::Construct => "construct",
            Class::Value => "value",
            Class::Function => "function",
            Class::Request => "request",
        }
    }
}

/// Whether a leaf is a bind leaf, and of which kind (schema/00 §9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bind {
    No,
    Held,
    Edge,
}

impl Bind {
    pub fn as_str(self) -> &'static str {
        match self {
            Bind::No => "no",
            Bind::Held => "held",
            Bind::Edge => "edge",
        }
    }
}

/// What `self.<path>` reads (schema/00 §10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Runtime {
    No,
    Resolved,
    Effective,
}

impl Runtime {
    pub fn as_str(self) -> &'static str {
        match self {
            Runtime::No => "no",
            Runtime::Resolved => "resolved",
            Runtime::Effective => "effective",
        }
    }
}

/// Whether an event's task starts a gesture chain (schema/00 §2, spec 06).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Activation {
    Yes,
    No,
    MatchingPress,
    Inherit,
}

impl Activation {
    pub fn as_str(self) -> &'static str {
        match self {
            Activation::Yes => "yes",
            Activation::No => "no",
            Activation::MatchingPress => "matching-press",
            Activation::Inherit => "inherit",
        }
    }
}

/// One filter argument of an event (`desen::SchemaArgument`, schema/00 §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchemaArgument {
    pub name: &'static str,
    /// Written like the `type` column.
    pub ty: &'static str,
    /// The default's source text; `"none"` for a required argument.
    pub default: &'static str,
    pub required: bool,
}

/// One `data.schema` entry (`desen::SchemaEntry`, schema/00 §2).
///
/// A column that does not apply to the entry's class holds its empty value:
/// `None`, `false`, `[]`, `no` or, for `default`, `"none"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchemaEntry {
    pub path: &'static str,
    pub class: Class,
    /// The `type` column: value type, signature or read type.
    pub ty: Option<&'static str>,
    /// A constant of the type, as source text; `"none"` when there is none.
    pub default: &'static str,
    /// The `static` column.
    pub is_static: bool,
    pub bind: Bind,
    pub shorthand: Option<&'static str>,
    /// The leaves a shorthand or composite assigns, in `data.schema` order.
    pub covers: &'static [&'static str],
    /// The composite token's fields: child segments.
    pub composite: &'static [&'static str],
    pub activators: &'static [&'static str],
    pub alternatives: &'static [&'static str],
    pub runtime: Runtime,
    pub animatable: bool,
    pub frame: bool,
    pub layout: bool,
    /// The value range in schema/00 §13.1 notation.
    pub range: Option<&'static str>,
    /// The key form after the path (schema/00 §15.6).
    pub key: Option<&'static str>,
    pub arguments: &'static [SchemaArgument],
    /// The event's fields; `None` for an event without payload.
    pub payload: Option<&'static str>,
    pub bubbles: bool,
    pub builtins: &'static [&'static str],
    pub activation: Activation,
    pub conventions: &'static [&'static str],
    pub gesture: bool,
    pub permission: Option<&'static str>,
    pub env: bool,
    pub syntax: Option<&'static str>,
    /// The options facet in schema/00 §15.2 notation.
    pub options: &'static str,
    pub tokens: bool,
    pub since: &'static str,
    /// The position among siblings, from 1; a domain's number for a domain.
    pub order: u16,
    pub meaning: &'static str,
}

impl SchemaEntry {
    /// The last path segment.
    pub fn name(&self) -> &'static str {
        self.path.rsplit('.').next().unwrap_or(self.path)
    }

    /// The parent path; `None` for a domain.
    pub fn parent(&self) -> Option<&'static str> {
        self.path.rsplit_once('.').map(|(parent, _)| parent)
    }

    /// The domain number, 1–23 (schema/00 §4.1).
    pub fn domain(&self) -> u16 {
        sort_key(self.path).and_then(|key| key.first().copied()).unwrap_or(0)
    }

    /// An ontology event: a handler written with its own path as the key,
    /// its filters in `arguments` (schema/00 §15.6).
    pub fn is_event(&self) -> bool {
        self.class == Class::Handler && self.key.is_none()
    }

    /// Whether the type column is optional (`T?`).
    pub fn is_optional(&self) -> bool {
        self.ty.is_some_and(|ty| ty.ends_with('?'))
    }
}

/// Every entry in ontology order (`self.data.schema.entries`).
pub fn entries() -> &'static [SchemaEntry] {
    ENTRIES
}

fn index_of(path: &str) -> Option<usize> {
    BY_NAME
        .binary_search_by(|(name, _)| name.as_bytes().cmp(path.as_bytes()))
        .ok()
        .and_then(|found| BY_NAME.get(found))
        .map(|(_, index)| usize::from(*index))
}

/// The entry of a known path.
pub fn entry(path: &str) -> Option<&'static SchemaEntry> {
    index_of(path).and_then(|index| ENTRIES.get(index))
}

/// The direct children of `path` in order; the domains for `""`. Unknown
/// paths and entries without children give nothing.
pub fn children(path: &str) -> impl Iterator<Item = &'static SchemaEntry> + use<> {
    let depth = if path.is_empty() { 0 } else { path.split('.').count() };
    let (start, end) = if path.is_empty() {
        (0, ENTRIES.len())
    } else {
        match index_of(path) {
            Some(index) => (index + 1, subtree_end(index)),
            None => (0, 0),
        }
    };
    ENTRIES.get(start..end).unwrap_or(&[]).iter().filter(move |e| e.path.split('.').count() == depth + 1)
}

/// The index just past the subtree of the entry at `index` (pre-order).
fn subtree_end(index: usize) -> usize {
    let Some(root) = ENTRIES.get(index) else { return index };
    let mut end = index + 1;
    while let Some(next) = ENTRIES.get(end) {
        let inside = next.path.len() > root.path.len()
            && next.path.starts_with(root.path)
            && next.path.as_bytes().get(root.path.len()) == Some(&b'.');
        if !inside {
            break;
        }
        end += 1;
    }
    end
}

/// The position of a known path in ontology pre-order (schema/00 §5).
///
/// Comparing these positions is the same as comparing the paths' sort-key
/// tuples. Unknown paths return `None`; callers order them after every known
/// path, by byte order (spec 08 §3.2).
pub fn order_key(path: &str) -> Option<u32> {
    index_of(path).and_then(|index| u32::try_from(index).ok())
}

/// The sort-key tuple of a known path: its prefixes' `order`s (schema/00 §5).
pub fn sort_key(path: &str) -> Option<&'static [u16]> {
    index_of(path).and_then(|index| SORT_KEYS.get(index)).copied()
}

/// Every known path in ontology pre-order.
pub fn paths() -> &'static [&'static str] {
    PATHS
}

/// The 23 domains in order.
pub fn domains() -> impl Iterator<Item = &'static SchemaEntry> {
    children("")
}

/// The domain with this number (1–23).
pub fn domain(number: u16) -> Option<&'static SchemaEntry> {
    domains().find(|e| e.order == number)
}

/// The domain a path belongs to, by its first segment.
pub fn domain_of(path: &str) -> Option<&'static SchemaEntry> {
    entry(path.split('.').next().unwrap_or(path)).filter(|e| e.parent().is_none())
}

fn of_class(path: &str, class: Class) -> Option<&'static SchemaEntry> {
    entry(path).filter(|e| e.class == class)
}

/// A handler entry by its path.
pub fn handler(path: &str) -> Option<&'static SchemaEntry> {
    of_class(path, Class::Handler)
}

/// Resolves the key of a handler line to its entry and the key part after
/// the path (schema/00 §4.3 rule 7, §15.6): `interaction.keyboard.key("Enter")`
/// gives `interaction.keyboard.key` and `("Enter")`; `events.on.submit`
/// gives `events.on` and `.submit`. The key part is not validated here.
pub fn handler_for_key(key: &str) -> Option<(&'static SchemaEntry, &str)> {
    let head_end = key.find('(').unwrap_or(key.len());
    let head = key.get(..head_end)?;
    if let Some(found) = handler(head) {
        return Some((found, key.get(head_end..)?));
    }
    // A prefix key (`events.on`, `events.capture`, `events.listen`) is
    // followed by a `.`-form key part; the longest prefix wins.
    let mut cut = head.len();
    while let Some(dot) = head.get(..cut).and_then(|prefix| prefix.rfind('.')) {
        let prefix = head.get(..dot)?;
        if let Some(found) = handler(prefix).filter(|e| e.key.is_some_and(|k| k.starts_with('.'))) {
            return Some((found, key.get(dot..)?));
        }
        cut = dot;
    }
    None
}

/// A readout entry by its path.
pub fn readout(path: &str) -> Option<&'static SchemaEntry> {
    of_class(path, Class::Readout)
}

/// A request entry by its path (`system.<group>.<name>`).
pub fn request(path: &str) -> Option<&'static SchemaEntry> {
    of_class(path, Class::Request)
}

/// Every function of the standard library, in ontology order.
pub fn functions() -> impl Iterator<Item = &'static SchemaEntry> {
    let (start, end) = match index_of("logic.functions") {
        Some(index) => (index + 1, subtree_end(index)),
        None => (0, 0),
    };
    ENTRIES.get(start..end).unwrap_or(&[]).iter().filter(|e| e.class == Class::Function)
}

/// A function by the short name calls use; short names are unique across
/// groups (spec 05 §14.1).
pub fn function(short_name: &str) -> Option<&'static SchemaEntry> {
    functions().find(|e| e.name() == short_name)
}
