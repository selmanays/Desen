use super::*;

const FILES: [(&str, &str); 3] = [
    (
        "templates/layer-chip.dsn",
        "thing layer-chip\n  structure.template: true\n  geometry.size: 32\n  appearance.fill.color: #DDDDDD\n\n  thing leaf\n    geometry.size: 16\n    appearance.fill.color: #FFD600\n\n  thing unavailable\n    existence.mounted: false\n",
    ),
    (
        "templates/layer-card.dsn",
        "thing layer-card\n  structure.template: true\n  structure.example: [{ name: calm }, { name: alert }]\n  geometry.size.width: 180\n  geometry.size.height: 140\n  appearance.fill.color: #FFFFFF\n\n  thing chips\n    structure.each: [1, 2] as $entry\n    structure.instance: layer-chip\n\n  thing content\n    structure.slot: default\n    geometry.size.width: 100\n    geometry.size.height: 60\n\n    thing fallback\n      geometry.size: 20\n      appearance.fill.color: #CCCCCC\n",
    ),
    (
        "pages/instance-layers.dsn",
        "page instance-layers\n  placements: { scene: { x: 40, y: 40 } }\n\nthing scene\n  geometry.size.width: 420\n  geometry.size.height: 300\n  layout.flow: horizontal\n  layout.distribution.gap: 20\n\n  thing first\n    structure.instance: layer-card\n\n    thing supplied\n      geometry.size: 20\n      appearance.fill.color: #CCCCCC\n\n    thing hidden\n      existence.mounted: false\n\n      thing inner\n        geometry.size: 20\n\n  thing second\n    structure.instance: layer-card\n",
    ),
];

const SCENE: &str = "pages/instance-layers.dsn#scene";

fn row(identity: &str) -> String {
    format!("{EDITOR_ROOT}/.sidebar/layers-panel/layer{}", key(identity))
}

fn selected(p: &mut Direct) -> Option<String> {
    let desen_core::value::Value::Record(value) = p.engine.state(EDITOR_ROOT, "selection")? else {
        return None;
    };
    let desen_core::value::Value::Text(id) = value.get("id")? else { return None };
    Some(id.to_string())
}

fn assert_only_row_selected(p: &Direct, identity: &str) {
    let selected_rows: Vec<_> = p
        .layer_rows()
        .into_iter()
        .filter(|id| state(p.tree().node(&p.engine.identity(*id).unwrap()), "selected") == Some("true"))
        .map(|id| p.engine.identity(id).unwrap().to_string())
        .collect();
    assert_eq!(selected_rows, [row(identity)], "only the exact descendant is highlighted");
}

#[test]
fn instance_layers_expand_runtime_children_and_select_their_exact_copy() {
    let mut p = Direct::start_with(archive_with(&FILES));
    p.press(p.page_row("instance-layers"));
    let first = format!("{SCENE}/first");
    let second = format!("{SCENE}/second");
    let before = p.engine.state(ROOT, "document").unwrap();
    for parent in [&first, &second] {
        assert!(p.engine.find(&format!("{}/.expand", row(parent))).is_some());
        for copy in [1, 2] {
            let leaf = format!("{parent}/.chips[{copy}]/.leaf");
            let layer = p.layer_row(&leaf);
            p.press(layer);
            assert_eq!(selected(&mut p).as_deref(), Some(leaf.as_str()));
            assert_only_row_selected(&p, &leaf);
            assert_selection_box(p.mark(), p.engine.bounds(p.drawn(SCENE, &leaf)));
            assert_eq!(p.field_value("appearance.fill.color").as_deref(), Some("#FFD600"));
            assert!(
                p.engine
                    .find(&format!("{EDITOR_ROOT}/.stage/workspace/selection/.corner[top-left]"))
                    .is_none(),
                "a private child has no resize handle"
            );
        }
        let unavailable = format!("{parent}/.chips[2]/.unavailable");
        p.select(&unavailable);
        assert_eq!(selected(&mut p).as_deref(), Some(unavailable.as_str()));
        assert_only_row_selected(&p, &unavailable);
        assert_eq!(p.field_value("existence.mounted").as_deref(), Some("false"));
        assert_eq!(p.mark(), None, "an unmounted runtime node has no drawn bounds");
    }
    let content = format!("{first}/.content");
    let supplied = format!("{first}/supplied");
    let hidden = format!("{first}/hidden");
    let inner = format!("{hidden}/inner");
    let labels = layer_names(&p);
    assert_eq!(labels.iter().filter(|label| *label == "supplied").count(), 1);
    assert_eq!(labels.iter().filter(|label| *label == "inner").count(), 1);
    let slot_name = p.engine.bounds(p.engine.find(&format!("{}/.name", row(&content))).unwrap()).unwrap();
    let supplied_name =
        p.engine.bounds(p.engine.find(&format!("{}/.name", row(&supplied))).unwrap()).unwrap();
    assert!(supplied_name.x > slot_name.x, "a caller fill appears inside its runtime slot");
    p.select(&supplied);
    assert_eq!(selected(&mut p).as_deref(), Some(supplied.as_str()));
    p.layer_row(&content);
    p.press(p.engine.find(&format!("{}/.expand", row(&content))).unwrap());
    for child in [&supplied, &hidden, &inner] {
        assert!(p.engine.find(&row(child)).is_none(), "the slot folds descendant {child}");
    }
    p.layer_row(&content);
    p.press(p.engine.find(&format!("{}/.expand", row(&content))).unwrap());
    assert!(p.engine.find(&row(&inner)).is_some(), "an undrawn source child is retained");
    p.select(&hidden);
    assert_eq!(selected(&mut p).as_deref(), Some(hidden.as_str()));
    assert_only_row_selected(&p, &hidden);
    p.select(&inner);
    assert_only_row_selected(&p, &inner);
    assert_eq!(
        p.engine.state(EDITOR_ROOT, "selection"),
        Some(desen_core::value::Value::record(
            [
                ("id".into(), desen_core::value::Value::Text(inner.into())),
                ("canvas".into(), desen_core::value::Value::Boolean(false)),
            ]
            .into_iter()
            .collect()
        ))
    );
    assert_eq!(p.engine.state(ROOT, "document"), Some(before));
}

#[test]
fn instance_layers_keep_runtime_descendants_in_their_variant_branch() {
    let mut p = Direct::start_with(archive_with(&FILES));
    p.press(p.page_row("layer-card"));
    let before = p.engine.state(ROOT, "document").unwrap();
    for (index, variant) in [(0, "calm"), (1, "alert")] {
        let branch = variant_row(&mut p, "layer-card", index);
        p.press(branch);
        let root = format!("templates/layer-card.dsn#layer-card[{variant}]");
        for copy in [1, 2] {
            let leaf = format!("{root}/chips[{copy}]/.leaf");
            let layer = p.layer_row(&leaf);
            p.press(layer);
            assert_eq!(selected(&mut p).as_deref(), Some(leaf.as_str()));
            assert_eq!(variant_value(&p, "name").as_deref(), Some(variant));
            assert_eq!(state(p.tree().node(&row(&leaf)), "selected"), Some("true"));
        }
        let branch = variant_row(&mut p, "layer-card", index);
        let branch_id = p.engine.identity(branch).unwrap();
        p.press(p.engine.find(&format!("{branch_id}/.expand")).unwrap());
        assert!(p.engine.find(&row(&format!("{root}/chips[2]/.leaf"))).is_none());
        assert!(p.engine.bounds(p.drawn(&root, &format!("{root}/chips[2]/.leaf"))).is_some());
        p.press(p.engine.find(&format!("{branch_id}/.expand")).unwrap());
    }
    let branch = variant_row(&mut p, "layer-card", 0);
    let branch_id = p.engine.identity(branch).unwrap();
    let leaf = "templates/layer-card.dsn#layer-card[calm]/chips[2]/.leaf";
    p.press(p.engine.find(&format!("{branch_id}/.expand")).unwrap());
    assert!(p.engine.find(&row(leaf)).is_none());
    p.select_root_caption("templates/layer-card.dsn#layer-card[alert]");
    p.select_root_caption("templates/layer-card.dsn#layer-card[calm]");
    assert!(p.engine.find(&row(leaf)).is_some(), "a main-example caption reveals its own branch");
    assert_eq!(p.engine.state(ROOT, "document"), Some(before));
}

#[test]
fn instance_layers_keep_the_selected_runtime_copy_when_its_variant_is_renamed() {
    let mut p = Direct::start_with(archive_with(&FILES));
    p.press(p.page_row("layer-card"));
    let branch = variant_row(&mut p, "layer-card", 1);
    p.press(branch);
    p.select("templates/layer-card.dsn#layer-card[alert]/chips[2]/.leaf");
    variant_assign(&mut p, "name", "urgent");
    let leaf = "templates/layer-card.dsn#layer-card[urgent]/chips[2]/.leaf";
    assert_eq!(selected(&mut p).as_deref(), Some(leaf));
    assert_eq!(variant_value(&p, "name").as_deref(), Some("urgent"));
    assert_eq!(p.field_value("appearance.fill.color").as_deref(), Some("#FFD600"));
    assert_eq!(state(p.tree().node(&row(leaf)), "selected"), Some("true"));
}

#[test]
fn instance_layers_include_each_page_example_with_one_slot_fill_per_runtime_copy() {
    let page = (
        "pages/page-instance-copies.dsn",
        "page page-instance-copies\n  placements: { copies: { x: 40, y: 40 } }\n\nthing copies\n  structure.screen: true\n  structure.parameters: { $showLater: boolean = false }\n  structure.example: [{ name: main }, { name: other, arguments: { showLater: true } }]\n  geometry.size.width: 180\n  geometry.size.height: 160\n\n  thing card\n    structure.instance: layer-card\n\n    thing supplied\n      geometry.size: 20\n      appearance.fill.color: #CCCCCC\n\n  thing later\n    existence.mounted: $showLater\n    structure.instance: layer-chip\n",
    );
    let mut files = FILES.to_vec();
    files.push(page);
    let mut p = Direct::start_with(archive_with(&files));
    p.press(p.page_row("page-instance-copies"));
    let source = "pages/page-instance-copies.dsn#copies/card";
    let fill_source = format!("{source}/supplied");
    assert!(p.engine.find(&row(source)).is_some(), "the authored instance stays one source row");
    assert_eq!(layer_names(&p).iter().filter(|label| *label == "card").count(), 1);
    assert_eq!(layer_names(&p).iter().filter(|label| *label == "supplied").count(), 2);
    for (index, name) in [(0, "main"), (1, "other")] {
        let root = format!("pages/page-instance-copies.dsn#copies[{name}]");
        let leaf = format!("{root}/card/.chips[2]/.leaf");
        p.select(&leaf);
        assert_eq!(selected(&mut p).as_deref(), Some(leaf.as_str()));
        assert_only_row_selected(&p, &leaf);
        assert_selection_box(p.mark(), p.engine.bounds(p.drawn(&root, &leaf)));
        let supplied = format!("{root}/card/supplied");
        p.select(if index == 0 { &fill_source } else { &supplied });
        assert_eq!(selected(&mut p).as_deref(), Some(supplied.as_str()));
        assert_only_row_selected(&p, if index == 0 { &fill_source } else { &supplied });
        let parent = format!("{root}/card/.chips[2]");
        p.press(p.engine.find(&format!("{}/.expand", row(&parent))).unwrap());
        assert!(p.engine.find(&row(&leaf)).is_none());
        p.select(&parent);
        let drawn = p.drawn(&root, &leaf);
        p.double_press(drawn);
        assert_eq!(selected(&mut p).as_deref(), Some(leaf.as_str()));
        assert!(p.engine.find(&row(&leaf)).is_some(), "canvas selection reveals its exact example path");
    }
    let later = "pages/page-instance-copies.dsn#copies/later";
    p.select(later);
    assert_eq!(
        p.engine.state(EDITOR_ROOT, "selection"),
        Some(desen_core::value::Value::record(
            [
                (
                    "id".into(),
                    desen_core::value::Value::text("pages/page-instance-copies.dsn#copies[main]/later")
                ),
                ("canvas".into(), desen_core::value::Value::Boolean(true)),
            ]
            .into_iter()
            .collect()
        )),
        "a source row selects its first CanvasNode even when only the later example draws it"
    );
    assert_eq!(p.mark(), None);
    let leaf = "pages/page-instance-copies.dsn#copies[other]/later/.leaf";
    p.select(leaf);
    assert_eq!(selected(&mut p).as_deref(), Some(leaf));
    assert_only_row_selected(&p, leaf);
}
