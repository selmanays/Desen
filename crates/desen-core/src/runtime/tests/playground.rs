//! The playground package (docs/mvp.md) running headless.

use super::*;
use crate::compile::tests::playground_package;

const ROOT: &str = "screens/playground.dsn#playground";

fn launch() -> Harness {
    prepare(Harness::launch(&playground_package()))
}

/// Every thing laid out as a size-less box at (240, 0) in the viewport, as
/// newborns without a size are.
fn prepare(mut h: Harness) -> Harness {
    h.host = Box::new(BoxHost { x: 240.0, y: 0.0, width: 0.0, height: 0.0 });
    h
}

fn relaunch(snapshot: Vec<([u8; 32], Vec<u8>)>) -> Harness {
    prepare(Harness::launch_with(&playground_package(), snapshot))
}

fn document_pages(h: &mut Harness) -> Vec<Value> {
    let root = h.find(ROOT);
    let Value::Record(document) = h.state(root, "document") else { panic!("no document") };
    let Some(Value::List(pages)) = document.get("children") else { panic!("no pages") };
    pages.to_vec()
}

fn field(value: &Value, name: &str) -> Value {
    match value {
        Value::Record(r) => r.get(name).cloned().unwrap_or(Value::None),
        _ => Value::None,
    }
}

/// Clicks the toolbar's tool button for `mode`.
fn choose_tool(h: &mut Harness, mode: &str) {
    let tool = h.find(&format!("{ROOT}/stage/toolbar/tool[{mode}]"));
    h.click(tool);
    let root = h.find(ROOT);
    assert_eq!(h.state(root, "tool"), Value::symbol(mode));
}

/// Clicks the canvas at a viewport point.
fn click_canvas(h: &mut Harness, x: f64, y: f64) -> TaskResult {
    let workspace = h.find(&format!("{ROOT}/stage/workspace"));
    let payload = Payload {
        fields: record(&[("type", Value::symbol("mouse")), ("count", Value::Number(1.0))]),
        calls: vec![(Rc::from("position"), PayloadCall::Point { x, y })],
    };
    h.fire(workspace, "interaction.pointer.click", payload).1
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
    // The first page is born with its name, as every page is (08 §8.3
    // create); its row is an instance of page-item.
    let first = &document_pages(&mut h)[0];
    assert_eq!(
        field(first, "properties"),
        record(&[("identity.metadata", record(&[("label", Value::text("Page 1"))]))])
    );
    let name = h.find(&format!("{}/.name", rows[0]));
    assert_eq!(h.leaf(name, "content.text.value"), Value::text("Page 1"));
    assert_eq!(h.state(root, "selection"), Value::None);
    assert!(h.rt.find(&format!("{ROOT}/properties-panel")).is_none(), "nothing is selected at launch");
    for tool in ["add", "select"] {
        h.find(&format!("{ROOT}/stage/toolbar/tool[{tool}]"));
    }
}

#[test]
fn the_add_tool_drops_a_newborn_where_the_canvas_was_clicked() {
    let mut h = launch();
    choose_tool(&mut h, "add");
    let result = click_canvas(&mut h, 340.0, 50.0);
    let diagnostics = h.diagnostics();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(result.effects.len(), 1, "the document changed, so it is stored");
    let root = h.find(ROOT);
    let pages = document_pages(&mut h);
    let Value::List(children) = field(&pages[0], "children") else { panic!() };
    assert_eq!(children.len(), 1);
    let id = field(&children[0], "id");
    assert_eq!(h.state(root, "selection"), id);
    assert_eq!(h.state(root, "tool"), Value::symbol("select"));
    let birth = h.state(root, "birth");
    assert_eq!(field(&birth, "id"), id);
    // The board lays out freely, so the newborn keeps the clicked point in
    // the board's local space.
    let position = field(&birth, "position");
    assert_eq!((field(&position, "x"), field(&position, "y")), (Value::Number(100.0), Value::Number(50.0)));
    // The canvas draws the newborn and the properties panel opened.
    let Value::Text(id) = id else { panic!() };
    h.find(&format!("{ROOT}/stage/workspace/board/.child[\"{id}\"]"));
    let rows = h.rt.things().iter().filter(|t| t.identity.contains("/properties-panel/row[")).count();
    assert!(rows > 100, "one row per assignable entry: {rows}");
}

/// The newborn's id after an Add click at a viewport point.
fn add_thing(h: &mut Harness, x: f64, y: f64) -> Rc<str> {
    choose_tool(h, "add");
    click_canvas(h, x, y);
    let root = h.find(ROOT);
    match h.state(root, "selection") {
        Value::Text(id) => id,
        other => panic!("nothing was selected: {other:?}"),
    }
}

#[test]
fn the_life_rule_removes_an_empty_newborn_when_the_selection_moves() {
    let mut h = launch();
    let id = add_thing(&mut h, 340.0, 50.0);
    // With the Select tool, a click on empty canvas clears the selection.
    click_canvas(&mut h, 900.0, 500.0);
    let diagnostics = h.diagnostics();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let root = h.find(ROOT);
    assert_eq!(h.state(root, "selection"), Value::None);
    assert_eq!(h.state(root, "birth"), Value::None);
    let pages = document_pages(&mut h);
    assert_eq!(pages.len(), 1, "the last page stays");
    assert_eq!(field(&pages[0], "children"), Value::list(Vec::new()), "the empty newborn is gone");
    assert!(h.rt.find(&format!("{ROOT}/stage/workspace/board/.child[\"{id}\"]")).is_none());
    assert!(h.rt.find(&format!("{ROOT}/properties-panel")).is_none());
}

/// The properties row for `path`; it shows the selected thing's value.
fn row(h: &Harness, path: &str) -> ThingRef {
    h.find(&format!("{ROOT}/properties-panel/row[\"{path}\"]"))
}

/// The field of the properties row for `path`.
fn row_field(h: &Harness, path: &str) -> ThingRef {
    h.find(&format!("{ROOT}/properties-panel/row[\"{path}\"]/.field"))
}

fn commit(h: &mut Harness, field: ThingRef, text: &str) -> TaskResult {
    let payload = Payload::record(record(&[
        ("value", Value::text(text)),
        ("cause", Value::symbol("enter")),
        ("changed", Value::Boolean(true)),
    ]));
    h.fire(field, "input.commit", payload).1
}

#[test]
fn a_property_row_commit_writes_the_document_and_persists_it() {
    let mut h = launch();
    let id = add_thing(&mut h, 340.0, 50.0);
    let field_thing = row_field(&h, "appearance.fill.color");
    let result = commit(&mut h, field_thing, "#FF0000");
    let diagnostics = h.diagnostics();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let pages = document_pages(&mut h);
    let Value::List(children) = field(&pages[0], "children") else { panic!() };
    let properties = field(&children[0], "properties");
    let red = Value::Color(crate::value::Color { r: 255, g: 0, b: 0, a: 255 });
    assert_eq!(field(&properties, "appearance.fill.color"), red);
    // The newborn took the point where it was dropped with its first
    // property.
    assert_eq!(field(&properties, "geometry.position.x"), Value::Number(100.0));
    assert_eq!(field(&properties, "geometry.position.y"), Value::Number(50.0));
    let root = h.find(ROOT);
    assert_eq!(h.state(root, "birth"), Value::None);
    assert_eq!(result.effects.len(), 1, "one storage write");
    // The row shows the stored value as canonical text.
    let fill = row(&h, "appearance.fill.color");
    assert_eq!(h.state(fill, "text"), Value::text("#FF0000"));
    // The canvas draws it with the color.
    let drawn = h.find(&format!("{ROOT}/stage/workspace/board/.child[\"{id}\"]"));
    assert_eq!(h.leaf(drawn, "appearance.fill.color"), red);

    // A relaunch from the storage snapshot restores the document; the
    // cleanup keeps things with properties.
    let snapshot = h.rt.storage_snapshot();
    let mut again = relaunch(snapshot);
    let diagnostics = again.diagnostics();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let restored = document_pages(&mut again);
    assert_eq!(restored, pages);
    again.find(&format!("{ROOT}/stage/workspace/board/.child[\"{id}\"]"));
}

/// docs/mvp.md, "Yaşam kuralı": a newborn left selected when the app closed
/// is cleaned up at the next launch, and the cleaned document is stored.
#[test]
fn a_relaunch_cleans_up_an_empty_newborn() {
    let mut h = launch();
    let id = add_thing(&mut h, 340.0, 50.0);
    let snapshot = h.rt.storage_snapshot();
    let mut again = relaunch(snapshot);
    let pages = document_pages(&mut again);
    assert_eq!(pages.len(), 1);
    assert_eq!(field(&pages[0], "children"), Value::list(Vec::new()));
    assert!(again.rt.find(&format!("{ROOT}/stage/workspace/board/.child[\"{id}\"]")).is_none());
    assert_eq!(again.launched.effects.len(), 1, "the launch task stores the cleaned document");
    assert!(again.diagnostics().is_empty());
}

/// Random clicks, commits and layout changes on the playground never panic
/// and never leave the tree inconsistent.
#[test]
fn random_input_never_breaks_the_playground() {
    let mut h = launch();
    let mut rng = crate::base::rng::SplitMix64::new(0x5eed);
    let texts = ["#FF0000", "12", "fill", "none", "\"Hi\"", "[", "set $x = 1", "{ $a = 1 }", "", "vertical"];
    for step in 0..300u64 {
        let things = h.rt.things();
        let pick = (rng.next_u64() % things.len() as u64) as usize;
        let thing = things[pick].thing;
        let fields: Vec<ThingRef> =
            things.iter().filter(|t| t.identity.ends_with("/.field")).map(|t| t.thing).collect();
        match rng.next_u64() % 5 {
            0 => {
                let x = (rng.next_u64() % 1200) as f64;
                let y = (rng.next_u64() % 800) as f64;
                if rng.next_u64().is_multiple_of(3) {
                    choose_tool(&mut h, "add");
                }
                click_canvas(&mut h, x, y);
            }
            1 => {
                h.click(thing);
            }
            2 | 3 if !fields.is_empty() => {
                let field = fields[(rng.next_u64() % fields.len() as u64) as usize];
                let text = texts[(rng.next_u64() % texts.len() as u64) as usize];
                commit(&mut h, field, text);
            }
            2 | 3 => {}
            _ => {
                let size = (rng.next_u64() % 50) as f64;
                h.host = Box::new(BoxHost { x: 240.0, y: 0.0, width: size, height: size });
                if h.rt.mark_layout_changed(&mut *h.host) {
                    let host = &mut *h.host;
                    h.rt.begin_task(host, TaskKind::Layout, 10_000.0 + step as f64);
                    h.rt.end_task(host);
                }
            }
        }
        let _ = h.rt.take_diagnostics();
        // Every listed thing is mounted and its parent is listed before it.
        let listed = h.rt.things();
        for (i, info) in listed.iter().enumerate() {
            assert!(h.rt.is_mounted(info.thing));
            if let Some(parent) = info.parent {
                assert!(listed[..i].iter().any(|p| p.thing == parent), "{}", info.identity);
            }
        }
    }
    assert!(!document_pages(&mut h).is_empty(), "the last page always stays");
}

/// docs/mvp.md, "Engine önkoşulları": a selection change updates the
/// hundreds of rows of the properties panel, which stay mounted.
/// `cargo test --release -- --ignored` prints the cost.
#[test]
#[ignore = "measurement"]
fn measure_a_selection_change() {
    let mut h = launch();
    let first = add_thing(&mut h, 340.0, 50.0);
    let field_thing = row_field(&h, "appearance.fill.color");
    commit(&mut h, field_thing, "#FF0000");
    add_thing(&mut h, 440.0, 150.0);
    let field_thing = row_field(&h, "appearance.fill.color");
    commit(&mut h, field_thing, "#00FF00");
    let layer_row =
        h.rt.things()
            .into_iter()
            .find(|t| t.identity.ends_with(&format!("layer[\"{first}\"]")))
            .map(|t| t.thing)
            .unwrap();
    let things = h.rt.things().len();
    let start = std::time::Instant::now();
    h.click(layer_row);
    let elapsed = start.elapsed();
    let root = h.find(ROOT);
    assert_eq!(h.state(root, "selection"), Value::Text(first));
    println!("selection change with {things} things mounted: {elapsed:?}");
}

/// Clicks "+ Page".
fn add_page(h: &mut Harness) {
    let new_page = h.find(&format!("{ROOT}/sidebar/pages-panel/new-page/.name"));
    h.click(new_page);
}

/// 08 §8.3: "+ Page" creates a page with its name and opens it as `open`
/// does, with nothing selected, and a page row opens its page and clears
/// the selection. A page is a unit of the project, not a thing on the
/// canvas, so an empty one stays.
#[test]
fn the_pages_panel_follows_the_document() {
    let mut h = launch();
    let root = h.find(ROOT);
    let newborn = add_thing(&mut h, 340.0, 50.0);
    add_page(&mut h);
    let diagnostics = h.diagnostics();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    let rows = page_rows(&h);
    assert_eq!(rows.len(), 2, "{rows:#?}");
    let labels: Vec<Value> = rows
        .iter()
        .map(|r| {
            let name = h.find(&format!("{r}/.name"));
            h.leaf(name, "content.text.value")
        })
        .collect();
    assert_eq!(labels, [Value::text("Page 1"), Value::text("Page 2")]);
    let pages = document_pages(&mut h);
    assert_eq!(
        field(&pages[1], "properties"),
        record(&[("identity.metadata", record(&[("label", Value::text("Page 2"))]))])
    );
    // The new page is open with nothing selected: no Properties panel and no
    // mark on the canvas. The empty newborn left behind went, as things do.
    assert_eq!(h.state(root, "pageId"), field(&pages[1], "id"));
    assert_eq!(h.state(root, "selection"), Value::None);
    assert!(h.rt.find(&format!("{ROOT}/properties-panel")).is_none());
    let mark = h.find(&format!("{ROOT}/stage/overlay/selection-mark"));
    assert_eq!(h.leaf(mark, "existence.visible"), Value::Boolean(false));
    assert_eq!(field(&pages[0], "children"), Value::list(Vec::new()), "{newborn} went with the selection");
    let current = h.find(&format!("{}/.name", rows[1]));
    assert_eq!(h.leaf(current, "content.text.weight"), Value::Number(600.0));
    // Opening the first page keeps the empty second one.
    let first = h.find(&format!("{}/.name", rows[0]));
    h.click(first);
    assert_eq!(page_rows(&h).len(), 2, "an empty page stays");
    assert_eq!(h.state(root, "pageId"), field(&pages[0], "id"));
    assert_eq!(h.state(root, "selection"), Value::None);
}

/// 08 §8.3 delete: the open page's row deletes it on a second press, and the
/// page before it opens. Only the open page's row has the button, and the
/// last page has none.
#[test]
fn the_open_page_is_deleted_on_a_second_press() {
    let mut h = launch();
    let root = h.find(ROOT);
    let only = page_rows(&h);
    assert!(h.rt.find(&format!("{}/.remove", only[0])).is_none(), "the last page stays");
    add_page(&mut h);
    let rows = page_rows(&h);
    let pages = document_pages(&mut h);
    assert!(h.rt.find(&format!("{}/.remove", rows[0])).is_none(), "only the open page's row deletes");
    let remove = h.find(&format!("{}/.remove", rows[1]));
    assert_eq!(h.leaf(remove, "content.text.value"), Value::text("×"));
    // The first press asks; opening another page takes the question back.
    h.click(remove);
    assert_eq!(h.leaf(remove, "content.text.value"), Value::text("Delete"));
    assert_eq!(page_rows(&h).len(), 2);
    let first = h.find(&format!("{}/.name", rows[0]));
    h.click(first);
    let second = h.find(&format!("{}/.name", rows[1]));
    h.click(second);
    let remove = h.find(&format!("{}/.remove", rows[1]));
    assert_eq!(h.leaf(remove, "content.text.value"), Value::text("×"));
    // Two presses delete it; the page before it opens.
    h.click(remove);
    h.click(remove);
    let diagnostics = h.diagnostics();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(document_pages(&mut h), vec![pages[0].clone()]);
    assert_eq!(page_rows(&h).len(), 1);
    assert_eq!(h.state(root, "pageId"), field(&pages[0], "id"));
    assert_eq!(h.state(root, "selection"), Value::None);
}

/// 08 §9.4 item 4: the page's own properties belong to its root, which the
/// Layers panel lists first. The root is the canvas itself: selecting it
/// draws no small square, and a frame once it has a size of its own.
#[test]
fn the_page_root_is_selected_from_the_layers_panel() {
    let mut h = launch();
    let root = h.find(ROOT);
    let row = h.find(&format!("{ROOT}/sidebar/layers-panel/page-root"));
    assert_eq!(h.leaf(row, "content.text.value"), Value::text("Page 1"));
    h.click(row);
    let pages = document_pages(&mut h);
    assert_eq!(h.state(root, "selection"), field(&pages[0], "id"));
    assert!(h.rt.find(&format!("{ROOT}/properties-panel")).is_some());
    let mark = h.find(&format!("{ROOT}/stage/overlay/selection-mark"));
    assert_eq!(h.leaf(mark, "existence.visible"), Value::Boolean(false), "no small square for a page");
    let width = row_field(&h, "geometry.size.width");
    commit(&mut h, width, "390");
    let height = row_field(&h, "geometry.size.height");
    commit(&mut h, height, "844");
    assert_eq!(h.leaf(mark, "existence.visible"), Value::Boolean(true), "a page with a size is framed");
    // Its name is its label, in both panels.
    let metadata = row_field(&h, "identity.metadata");
    commit(&mut h, metadata, "{ label: \"Home\" }");
    assert_eq!(h.leaf(row, "content.text.value"), Value::text("Home"));
    let name = h.find(&format!("{}/.name", page_rows(&h)[0]));
    assert_eq!(h.leaf(name, "content.text.value"), Value::text("Home"));
    let diagnostics = h.diagnostics();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

/// The label of the Layers row of `id`.
fn layer_label(h: &mut Harness, id: &str) -> Value {
    let row = h.find(&format!("{ROOT}/sidebar/layers-panel/layer[\"{id}\"]"));
    h.leaf(row, "content.text.value")
}

/// schema/01 I3: only a text `label` in `identity.metadata` is a label;
/// any other value falls back to the row's place in the tree.
#[test]
fn only_a_text_label_names_a_layer() {
    let mut h = launch();
    let id = add_thing(&mut h, 340.0, 50.0);
    let metadata = row_field(&h, "identity.metadata");
    commit(&mut h, metadata, "{ label: \"Header\" }");
    assert_eq!(layer_label(&mut h, &id), Value::text("Header"));
    let metadata = row_field(&h, "identity.metadata");
    commit(&mut h, metadata, "{ label: 5 }");
    let diagnostics = h.diagnostics();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(layer_label(&mut h, &id), Value::text("thing-1"));
}

/// Selects `id` through its Layers row.
fn select(h: &mut Harness, id: &str) {
    let layer = h.find(&format!("{ROOT}/sidebar/layers-panel/layer[\"{id}\"]"));
    h.click(layer);
    let root = h.find(ROOT);
    assert_eq!(h.state(root, "selection"), Value::text(id));
}

/// Text the designer typed into a field: the engine's two-way write of
/// `input.value` (schema/03 I5), with no commit.
fn type_into(h: &mut Harness, field: ThingRef, text: &str) {
    h.time += 16.0;
    let host = &mut *h.host;
    h.rt.begin_task(host, TaskKind::Input { activation: true }, h.time);
    assert!(matches!(
        h.rt.builtin_write(host, field, crate::leaf!("input.value"), Value::text(text)),
        Ok(true)
    ));
    h.rt.end_task(host);
}

/// Every thing of the properties rows with its mount order number.
fn row_things(h: &Harness) -> Vec<(Rc<str>, ThingRef, u64)> {
    h.rt.things()
        .into_iter()
        .filter(|t| t.identity.contains("/properties-panel/row["))
        .map(|t| (t.identity, t.thing, t.mount_seq))
        .collect()
}

/// The rows are keyed by their path: a new selection keeps every row
/// mounted, and each shows the new thing's value.
#[test]
fn a_new_selection_keeps_the_rows_and_shows_its_values() {
    let mut h = launch();
    let first = add_thing(&mut h, 340.0, 50.0);
    let fill = row_field(&h, "appearance.fill.color");
    commit(&mut h, fill, "#FF0000");
    let second = add_thing(&mut h, 440.0, 150.0);
    assert_eq!(row_field(&h, "appearance.fill.color"), fill, "the row outlived the selection");
    commit(&mut h, fill, "#00FF00");
    let rows = row_things(&h);
    assert!(rows.len() > 300, "{}", rows.len());
    let fill_row = row(&h, "appearance.fill.color");
    let x_row = row(&h, "geometry.position.x");
    for (id, color, x) in
        [(&first, "#FF0000", "100"), (&second, "#00FF00", "200"), (&first, "#FF0000", "100")]
    {
        select(&mut h, id);
        assert_eq!(row_things(&h), rows, "no row remounted");
        assert_eq!(h.state(fill_row, "text"), Value::text(color));
        assert_eq!(h.leaf(fill, "input.value"), Value::text(color));
        assert_eq!(h.state(x_row, "text"), Value::text(x));
    }
    let diagnostics = h.diagnostics();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

/// A row keeps nothing of the thing it showed before: an error, and text
/// that is not the stored text, are gone on the next thing, also where both
/// things show the same value. The engine commits typed text before the
/// press that changes the selection (06 §9.3 item 4); so does this test.
#[test]
fn a_row_starts_over_on_a_new_selection() {
    let mut h = launch();
    let first = add_thing(&mut h, 340.0, 50.0);
    let fill = row_field(&h, "appearance.fill.color");
    commit(&mut h, fill, "#FF0000");
    let second = add_thing(&mut h, 440.0, 150.0);
    commit(&mut h, fill, "#00FF00");
    // Neither thing has a text; unquoted `Hello` is an error (docs/mvp.md).
    let text_row = row(&h, "content.text.value");
    let text_field = row_field(&h, "content.text.value");
    let error = format!("{ROOT}/properties-panel/row[\"content.text.value\"]/.error");
    type_into(&mut h, text_field, "Hello");
    commit(&mut h, text_field, "Hello");
    assert!(matches!(h.state(text_row, "error"), Value::Text(_)), "an error");
    h.find(&error);
    assert_eq!(h.state(text_row, "text"), Value::text("Hello"));
    select(&mut h, &first);
    assert_eq!(h.state(text_row, "error"), Value::None);
    assert!(h.rt.find(&error).is_none(), "the error line is gone");
    assert_eq!(h.state(text_row, "text"), Value::text(""));
    assert_eq!(h.leaf(text_field, "input.value"), Value::text(""));
    // Spaces alone are the stored value, none, but not its text.
    type_into(&mut h, text_field, "   ");
    commit(&mut h, text_field, "   ");
    assert_eq!(h.state(text_row, "text"), Value::text("   "));
    select(&mut h, &second);
    assert_eq!(h.state(text_row, "text"), Value::text(""), "the spaces stay behind");
    assert_eq!(h.leaf(text_field, "input.value"), Value::text(""));
    let pages = document_pages(&mut h);
    let Value::List(children) = field(&pages[0], "children") else { panic!() };
    for child in children.iter() {
        assert_eq!(field(&field(child, "properties"), "content.text.value"), Value::None);
    }
    let diagnostics = h.diagnostics();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

/// Tabbing through the panel ends a session in every row, each with an
/// unchanged commit. Those rows hold nothing, so a new selection runs no
/// watcher for them and stays within the follow-up budget (07 §3.4).
#[test]
fn a_new_selection_runs_only_the_rows_that_change() {
    let mut h = launch();
    let first = add_thing(&mut h, 340.0, 50.0);
    let fill = row_field(&h, "appearance.fill.color");
    commit(&mut h, fill, "#FF0000");
    add_thing(&mut h, 440.0, 150.0);
    commit(&mut h, fill, "#00FF00");
    let fields: Vec<ThingRef> =
        h.rt.things()
            .into_iter()
            .filter(|t| t.identity.contains("/properties-panel/row[") && t.identity.ends_with("/.field"))
            .map(|t| t.thing)
            .collect();
    assert!(fields.len() > 300, "{}", fields.len());
    for field in fields {
        let Value::Text(text) = h.leaf(field, "input.value") else { panic!("a text") };
        commit(&mut h, field, &text);
    }
    select(&mut h, &first);
    let diagnostics = h.diagnostics();
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
    assert_eq!(h.state(row(&h, "appearance.fill.color"), "text"), Value::text("#FF0000"));
}
