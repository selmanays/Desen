//! `data.schema`: the ontology as engine data (spec schema/00).
//!
//! The tables are generated from the domain files in `docs/language/schema`;
//! the docs are the single source and a generator check keeps them in sync.

#[rustfmt::skip]
mod order_table;

use order_table::{PATHS_BY_NAME, PATHS_IN_ORDER};

/// The position of a known path in ontology pre-order (schema/00 §5).
///
/// Comparing these positions is the same as comparing the paths' sort-key
/// tuples. Unknown paths return `None`; callers order them after every known
/// path, by byte order (spec 08 §3.2).
pub fn order_key(path: &str) -> Option<u32> {
    PATHS_BY_NAME
        .binary_search_by(|(name, _)| name.as_bytes().cmp(path.as_bytes()))
        .ok()
        .and_then(|index| PATHS_BY_NAME.get(index))
        .map(|(_, order)| *order)
}

/// Every known path in ontology pre-order.
pub fn paths() -> &'static [&'static str] {
    PATHS_IN_ORDER
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domains_come_in_ontology_order() {
        let domains: Vec<&str> = paths().iter().copied().filter(|p| !p.contains('.')).collect();
        assert_eq!(domains.len(), 23);
        assert_eq!(domains.first(), Some(&"identity"));
        assert_eq!(domains.last(), Some(&"structure"));
    }

    #[test]
    fn an_entry_comes_right_before_its_subtree() {
        let group = order_key("layout.distribution.padding").unwrap();
        let leaf = order_key("layout.distribution.padding.start").unwrap();
        assert!(group < leaf);
        assert!(order_key("identity.id").unwrap() < order_key("layout.flow").unwrap());
        assert!(order_key("state.local").unwrap() < order_key("structure.instance").unwrap());
    }

    #[test]
    fn unknown_paths_have_no_order() {
        assert_eq!(order_key("appearance.nothing"), None);
    }
}
