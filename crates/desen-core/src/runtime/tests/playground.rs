//! The playground package (docs/mvp.md) running headless.

use super::*;
use crate::compile::tests::playground_package;

const ROOT: &str = "screens/playground.dsn#playground";

fn launch() -> Harness {
    Harness::launch(&playground_package())
}

fn page_rows(h: &Harness) -> Vec<String> {
    h.rt.things()
        .into_iter()
        .map(|t| t.identity.to_string())
        .filter(|i| i.starts_with(&format!("{ROOT}/sidebar/pages-panel/page[")) && !i.contains("/."))
        .collect()
}

#[test]
fn launch_mounts_the_entry_screen_with_one_page() {
    let mut h = launch();
    let diagnostics = h.diagnostics();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let root = h.find(ROOT);
    assert_eq!(h.rt.root(), Some(root));
    let Value::Record(document) = h.state(root, "document") else { panic!() };
    let Some(Value::List(pages)) = document.get("children") else { panic!() };
    assert_eq!(pages.len(), 1);
    let rows = page_rows(&h);
    assert_eq!(rows.len(), 1, "{rows:#?}");
    // The page row is an instance of page-item: its label comes from its
    // place in the list.
    let row = h.find(&rows[0]);
    assert_eq!(h.leaf(row, "content.text.value"), Value::text("Page 1"));
    assert_eq!(h.state(root, "selection"), Value::None);
    assert!(h.rt.find(&format!("{ROOT}/properties-panel")).is_none(), "nothing is selected at launch");
    for tool in ["add", "select"] {
        h.find(&format!("{ROOT}/stage/toolbar/tool[{tool}]"));
    }
}
