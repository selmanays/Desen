//! What the runtime takes from the checker's static types:
//!
//! - the default key of every `structure.each` line that writes no `key`
//!   (03 §8.3 item 1, 05 §3.3 item 4: it comes from the static element
//!   type);
//! - the test positions whose static type is `any`, which cast their value
//!   to boolean where another test position tests presence (05 §8.4 item 2,
//!   §12 item 2).
//!
//! `type_package` walks a package the way `check` does, on the package as
//! given (no normal form). Lines are recorded by file path and the index of
//! the thing in its file's tree. A test inside a document value is recorded
//! by the address of its node: the package's nodes are shared through `Rc`
//! by every clone of it, so a program lowered from the same package finds
//! the node again, and `Typing` holds the value so the address stays that
//! node's.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::{Checker, Site};
use crate::syntax::span_addr;
use crate::value::Value;

/// The default key of a `structure.each` line that writes no `key`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EachKey {
    /// The `key f` field of the named element type.
    Field(Rc<str>),
    /// The item itself (a scalar or symbol element), or a map's key.
    Item,
    /// The element type gives no default key: `any`, or a type that
    /// needs a written `key` (D3302).
    None,
}

/// The static facts `type_package` records.
#[derive(Debug, Default)]
pub struct Typing {
    each: BTreeMap<(String, u32), EachKey>,
    /// Test nodes of type `any` by address, with their values.
    any_tests: BTreeMap<usize, Value>,
    /// `logic.when(c)` keys whose condition has type `any`: file path,
    /// thing index and the key.
    any_whens: BTreeSet<(String, u32, String)>,
}

impl Typing {
    /// The default key of the `structure.each` line of a thing, by its
    /// file's path (`screens/s.dsn`) and its index in the file's tree.
    pub fn each_key(&self, file: &str, thing: u32) -> Option<&EachKey> {
        self.each.get(&(file.to_string(), thing))
    }

    /// The test positions of type `any` in the package's values: `? :`,
    /// `if` and guard tests, as the values whose nodes they are.
    pub fn any_tests(&self) -> impl Iterator<Item = &Value> {
        self.any_tests.values()
    }

    /// Whether the condition of the `logic.when(c)` key `key` of a thing has
    /// type `any`.
    pub fn is_any_when(&self, file: &str, thing: u32, key: &str) -> bool {
        self.any_whens.contains(&(file.to_string(), thing, key.to_string()))
    }
}

impl Checker<'_> {
    /// The file path and thing index of a site.
    fn site_path(&self, site: Site) -> Option<(String, u32)> {
        let model = self.model?;
        let tree = model.tree(site.tree)?;
        Some((model.file(tree.file)?.path.clone(), site.thing))
    }

    /// Records the default key of the `structure.each` line of `site`.
    pub(crate) fn record_each_key(&mut self, site: Site, key: EachKey) {
        if self.typing.is_none() {
            return;
        }
        let Some(path) = self.site_path(site) else { return };
        if let Some(typing) = &mut self.typing {
            typing.each.insert(path, key);
        }
    }

    /// Records a test of type `any`. Types computed quietly (probes, lazy
    /// declaration types) are not the walk's own and are left out.
    pub(crate) fn record_any_test(&mut self, test: &Value) {
        if self.quiet > 0 {
            return;
        }
        let (Some(typing), Some(node)) = (&mut self.typing, test.as_node()) else { return };
        typing.any_tests.insert(span_addr(node), test.clone());
    }

    /// Records a `logic.when(c)` key of `site` whose condition has type
    /// `any`.
    pub(crate) fn record_any_when(&mut self, site: Site, key: &str) {
        if self.typing.is_none() || self.quiet > 0 {
            return;
        }
        let Some((file, thing)) = self.site_path(site) else { return };
        if let Some(typing) = &mut self.typing {
            typing.any_whens.insert((file, thing, key.to_string()));
        }
    }
}
