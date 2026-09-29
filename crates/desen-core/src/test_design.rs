//! Authored presentation for focused engine tests. Missing-value regressions
//! use bare scenes; this fixture supplies no values to the product runtime.

use crate::value::Value;
use std::collections::BTreeMap;

pub(crate) fn presentation() -> BTreeMap<&'static str, Value> {
    thread_local! {
        static VALUES: BTreeMap<&'static str, Value> = include_str!("../tests/fixtures/presentation.properties")
            .lines().filter(|line| !line.starts_with('#')).filter_map(|line| line.split_once(": "))
            .map(|(path, value)| (path, crate::syntax::parse_expr(value).expect("authored test value"))).collect();
    }
    VALUES.with(Clone::clone)
}

#[path = "../tests/support/environment.rs"]
mod host;
pub(crate) use host::environment;

/// Presentation authored by tests concerned with routing/layout rather than
/// missing values. Sources and templates still win at their ordinary rank.
pub(crate) fn source(path: &str, text: &str) -> String {
    use crate::syntax::document::{File, Member, ThingTree};
    fn tree(tree: &mut ThingTree) {
        for thing in &mut tree.things {
            if thing.property("structure.instance").is_some() || thing.property("structure.spread").is_some()
            {
                continue;
            }
            let input = thing.property("input.type").is_some();
            let text = input || thing.property("content.text.value").is_some();
            let scroll = thing.property("scroll.scrollable").is_some();
            for (path, value) in presentation() {
                if matches!(path, "scroll.offset" | "interaction.focus.focused")
                    || (path.starts_with("input.") && !input)
                    || (path.starts_with("content.text.") && !text)
                    || (path.starts_with("scroll.") && !scroll)
                {
                    continue;
                }
                let supplied = thing.properties.iter().any(|(key, _)| {
                    key == path || crate::schema::entry(key).is_some_and(|e| e.covers.contains(&path))
                });
                if !supplied {
                    thing.properties.push((path.into(), Member::new(value)));
                }
            }
        }
    }
    let (file, diagnostics) = crate::syntax::parse_file(path, text.as_bytes());
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let mut file = file.expect("fixture file");
    match &mut file {
        File::Thing(things) => tree(things),
        File::Page(page) => {
            for things in &mut page.trees {
                tree(things);
            }
        }
        _ => {}
    }
    crate::syntax::format_file(&file).expect("fixture format")
}
