//! What the runtime takes from the checker's static types: the default key
//! of every `structure.each` line that writes no `key` (03 §8.3 item 1,
//! 05 §3.3 item 4: it comes from the static element type).
//!
//! `typing` walks a package the way `check` does, on the package as given
//! (no normal form), and keeps what it records by file path and the index
//! of the thing in its file's tree.

use std::collections::BTreeMap;
use std::rc::Rc;

use super::{Checker, Site};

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

/// The static facts `typing` records.
#[derive(Debug, Default)]
pub struct Typing {
    each: BTreeMap<(String, u32), EachKey>,
}

impl Typing {
    /// The default key of the `structure.each` line of a thing, by its
    /// file's path (`screens/s.dsn`) and its index in the file's tree.
    pub fn each_key(&self, file: &str, thing: u32) -> Option<&EachKey> {
        self.each.get(&(file.to_string(), thing))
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
}
