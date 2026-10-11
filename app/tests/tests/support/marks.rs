use super::*;

const PURPLE: [u8; 4] = [0x97, 0x47, 0xFF, 0xFF];
const BLUE: [u8; 4] = [0x0D, 0x99, 0xFF, 0xFF];
const MARK_ROOT: &str = "pages/mark-scene.dsn#card";
const MARK_TEMPLATE: &str = "templates/mark-card.dsn#mark-card[normal]";
const PLAIN_ROOT: &str = "pages/mark-scene.dsn#plain[normal]";
const MARK_FILES: [(&str, &str); 3] = [
    (
        "templates/mark-badge.dsn",
        "thing mark-badge\n  structure.template: true\n  geometry.size.width: 100\n  geometry.size.height: 56\n  layout.flow: free\n  appearance.fill.color: #DDDDDD\n\n  thing leaf\n    geometry.position.x: 20\n    geometry.position.y: 8\n    geometry.size.width: 60\n    geometry.size.height: 40\n    appearance.fill.color: #FFD600\n",
    ),
    (
        "templates/mark-card.dsn",
        "thing mark-card\n  structure.template: true\n  structure.example: [{ name: normal }]\n  geometry.size.width: 240\n  geometry.size.height: 180\n  layout.flow: free\n  appearance.fill.color: #FFFFFF\n\n  thing label\n    geometry.position.x: 20\n    geometry.position.y: 20\n    geometry.size.width: 80\n    geometry.size.height: 14\n    appearance.fill.color: #DDDDDD\n\n  thing badge\n    geometry.position.x: 130\n    geometry.position.y: 20\n    structure.instance: mark-badge\n\n  thing slot\n    structure.slot: default\n    geometry.position.x: 20\n    geometry.position.y: 90\n    geometry.size.width: 160\n    geometry.size.height: 75\n    layout.flow: free\n    appearance.fill.color: #EEEEEE\n",
    ),
    (
        "pages/mark-scene.dsn",
        "page mark-scene\n  placements: { card: { x: 40, y: 40 }, plain: { x: 340, y: 40 } }\n\nthing card\n  structure.instance: mark-card\n\n  thing supplied\n    geometry.position.x: 10\n    geometry.position.y: 10\n    geometry.size.width: 100\n    geometry.size.height: 60\n    layout.flow: free\n    appearance.fill.color: #CCCCCC\n\n    thing inner\n      geometry.position.x: 12\n      geometry.position.y: 10\n      geometry.size.width: 60\n      geometry.size.height: 40\n      appearance.fill.color: #FFD600\n\nthing plain\n  structure.screen: true\n  structure.example: [{ name: normal }]\n  geometry.size.width: 180\n  geometry.size.height: 120\n  layout.flow: free\n  appearance.fill.color: #FFFFFF\n\n  thing child\n    geometry.position.x: 20\n    geometry.position.y: 20\n    geometry.size.width: 60\n    geometry.size.height: 40\n    appearance.fill.color: #DDDDDD\n",
    ),
];

fn leave_drawing(p: &mut Direct) {
    let (x, y) = p.center(part(p, "stage/toolbar/.select"));
    p.pointer(PointerPhase::Move, x, y);
    p.tick();
}

fn caption_point(p: &Direct, root: &str) -> (f32, f32) {
    let (_, b) = example_name(p, root);
    ((b.x + b.width / 2.0) as f32, (b.y + b.height / 2.0) as f32)
}

fn select_caption(p: &mut Direct, root: &str) {
    let (x, y) = caption_point(p, root);
    p.click(x, y);
    p.tick();
}

fn selected_id(p: &mut Direct) -> Option<String> {
    let desen_core::value::Value::Record(record) = p.engine.state(EDITOR_ROOT, "selection")? else {
        return None;
    };
    let desen_core::value::Value::Text(id) = record.get("id")? else { return None };
    Some(id.to_string())
}

fn no_transform_cursor(out: &desen_frame::TickOutput) {
    assert!(
        !out.requests.iter().any(|r| matches!(
            r,
            desen_frame::Request::Cursor {
                kind: desen_frame::Cursor::Rotate
                    | desen_frame::Cursor::ResizeHorizontal
                    | desen_frame::Cursor::ResizeVertical
                    | desen_frame::Cursor::ResizeDiagonalDown
                    | desen_frame::Cursor::ResizeDiagonalUp,
                ..
            }
        )),
        "instance transformation zones are inactive: {:?}",
        out.requests
    );
}

fn solid_band(p: &Direct, thing: u64, width: u32, color: [u8; 4]) {
    let b = p.engine.bounds(thing).unwrap();
    let (x, y) = ((b.x + b.width / 2.0) as u32, b.y as u32);
    for offset in 1..=width {
        assert_eq!(pixel(&p.pixels, x, y - offset), color, "outside band {offset}: {b:?}");
    }
    assert_ne!(pixel(&p.pixels, x, y - width - 1), color, "the band ends: {b:?}");
}

fn dashed_band(p: &Direct, thing: u64) {
    let b = p.engine.bounds(thing).unwrap();
    let (left, right, y) = (b.x as u32 + 3, (b.x + b.width) as u32 - 3, b.y as u32);
    // Rounded dash ends partially cover pixels; detect their purple tint.
    let purple = |x, y| {
        let [r, g, b, _] = pixel(&p.pixels, x, y);
        r > g.saturating_add(12) && b > r.saturating_add(12)
    };
    let marked = (left..right).filter(|&x| purple(x, y - 1)).count();
    if marked == 0 {
        p.save("instance-child-marks");
    }
    assert!(
        marked > 5 && marked < (right - left) as usize - 5,
        "short purple dashes and gaps: {b:?}, {marked}"
    );
    assert!(
        (left..right - 1).any(|x| purple(x, y - 1) && purple(x + 1, y - 1)),
        "the short dashes extend beyond a dot: {b:?}"
    );
    assert!((left..right).all(|x| !purple(x, y - 2)), "the dashed outline is exactly one pixel thick: {b:?}");
}

fn caption_has_color(p: &Direct, root: &str, color: [u8; 4]) -> bool {
    let (_, b) = example_name(p, root);
    (b.y as u32..(b.y + b.height) as u32)
        .flat_map(|y| (b.x as u32..(b.x + b.width) as u32).map(move |x| (x, y)))
        .any(|(x, y)| {
            let [r, g, b, _] = pixel(&p.pixels, x, y);
            b > 200
                && if color == PURPLE {
                    r > g.saturating_add(12) && b > r.saturating_add(12)
                } else {
                    g > r.saturating_add(12) && b > g.saturating_add(12)
                }
        })
}

#[test]
fn template_marks_are_purple_while_ordinary_things_stay_blue() {
    let mut p = Direct::start_with(archive_with(&MARK_FILES));
    p.press(p.page_row("mark-card"));
    let root = p.drawn(MARK_TEMPLATE, MARK_TEMPLATE);
    let b = p.engine.bounds(root).unwrap();
    p.pointer(PointerPhase::Move, (b.x + 220.0) as f32, (b.y + 160.0) as f32);
    p.tick();
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/hover")).is_none());
    assert!(!caption_has_color(&p, MARK_TEMPLATE, PURPLE), "a root body does not color its caption");
    let (x, y) = caption_point(&p, MARK_TEMPLATE);
    p.pointer(PointerPhase::Move, x, y);
    p.tick();
    solid_band(&p, root, 2, PURPLE);
    assert!(caption_has_color(&p, MARK_TEMPLATE, PURPLE), "hover colors the template's caption");
    select_caption(&mut p, MARK_TEMPLATE);
    leave_drawing(&mut p);
    solid_band(&p, root, 1, PURPLE);
    assert!(caption_has_color(&p, MARK_TEMPLATE, PURPLE), "selection keeps the caption purple");
    let handle =
        p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/selection/.corner[top-left]")).unwrap();
    let h = p.engine.bounds(handle).unwrap();
    assert_eq!(pixel(&p.pixels, h.x as u32 + 2, h.y as u32 + 2), [255; 4]);

    p.press(p.page_row("mark-scene"));
    let plain = p.drawn(PLAIN_ROOT, PLAIN_ROOT);
    select_caption(&mut p, PLAIN_ROOT);
    leave_drawing(&mut p);
    solid_band(&p, plain, 1, BLUE);
}

#[test]
fn instance_roots_mark_all_immediate_children_and_forbid_descendant_drag() {
    let mut p = Direct::start_with(archive_with(&MARK_FILES));
    p.press(p.page_row("mark-scene"));
    let root = p.drawn(MARK_ROOT, MARK_ROOT);
    let children =
        ["/.label", "/.badge", "/.slot"].map(|path| p.drawn(MARK_ROOT, &format!("{MARK_ROOT}{path}")));
    let badge_leaf = p.drawn(MARK_ROOT, &format!("{MARK_ROOT}/.badge/.leaf"));
    let b = p.engine.bounds(root).unwrap();
    p.pointer(PointerPhase::Move, (b.x + 220.0) as f32, (b.y + 160.0) as f32);
    p.tick();
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/hover")).is_none());
    assert_eq!(selected_id(&mut p), None);
    let (x, y) = caption_point(&p, MARK_ROOT);
    p.pointer(PointerPhase::Move, x, y);
    p.tick();
    solid_band(&p, root, 2, PURPLE);
    for child in children {
        dashed_band(&p, child);
    }
    let leaf = p.engine.bounds(badge_leaf).unwrap();
    assert_ne!(
        pixel(&p.pixels, (leaf.x + 10.0) as u32, leaf.y as u32 - 1),
        PURPLE,
        "grandchildren remain unmarked"
    );
    select_caption(&mut p, MARK_ROOT);
    leave_drawing(&mut p);
    solid_band(&p, root, 1, PURPLE);
    for child in children {
        let b = p.engine.bounds(child).unwrap();
        assert_ne!(
            pixel(&p.pixels, (b.x + 10.0) as u32, b.y as u32 - 1),
            PURPLE,
            "selection does not expose passive child outlines"
        );
    }
    let handle =
        p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/selection/.corner[top-left]")).unwrap();
    let h = p.engine.bounds(handle).unwrap();
    assert_eq!(pixel(&p.pixels, h.x as u32 + 2, h.y as u32 + 2), [255; 4]);

    p.t += desen_core::interaction::constants::MULTI_CLICK_MS + 1.0;
    p.press(children[1]);
    assert_eq!(selected_id(&mut p).as_deref(), Some(MARK_ROOT), "single click retains the parent");
    p.double_press(children[1]);
    leave_drawing(&mut p);
    solid_band(&p, children[1], 1, PURPLE);
    let leaf = p.engine.bounds(badge_leaf).unwrap();
    assert_ne!(
        pixel(&p.pixels, (leaf.x + 10.0) as u32, leaf.y as u32 - 1),
        PURPLE,
        "selected nested instance does not expose its children"
    );
    let label = p.engine.bounds(children[0]).unwrap();
    assert_ne!(
        pixel(&p.pixels, (label.x + 10.0) as u32, label.y as u32 - 1),
        PURPLE,
        "entering the nested instance changes the outlined child scope"
    );

    // Both a private template node and a caller-authored slot fill live under the instance at runtime.
    let supplied = format!("{MARK_ROOT}/supplied");
    let inner = format!("{supplied}/inner");
    let slot_inner = format!(
        "{}/.child{}/.child{}",
        drawn_identity(MARK_ROOT, &format!("{MARK_ROOT}/.slot")),
        key(&supplied),
        key(&inner)
    );
    let slot_inner =
        p.engine.find(&slot_inner).expect("the slot fill keeps its caller identity under its runtime parent");
    for (path, child) in
        [("/.label", children[0]), ("/.badge/.leaf", badge_leaf), ("/supplied/inner", slot_inner)]
    {
        select_caption(&mut p, MARK_ROOT);
        let (x, y) = p.center(child);
        // Each double-click enters one actual runtime edge, including the slot and its caller-authored fill.
        let steps = match path {
            "/.label" => 1,
            "/.badge/.leaf" => 2,
            _ => 3,
        };
        for _ in 0..steps {
            let parent = selected_id(&mut p);
            p.t += desen_core::interaction::constants::MULTI_CLICK_MS + 1.0;
            p.click(x, y);
            assert_eq!(selected_id(&mut p), parent, "a single click cannot enter a child");
            p.double_press(child);
            let selected = p.engine.state(EDITOR_ROOT, "selection").unwrap();
            if matches!(&selected, desen_core::value::Value::Record(r) if r.get("id") == Some(&desen_core::value::Value::Text(format!("{MARK_ROOT}{path}").into())))
            {
                break;
            }
        }
        let desen_core::value::Value::Record(selected) = p.engine.state(EDITOR_ROOT, "selection").unwrap()
        else {
            panic!("the descendant is selected");
        };
        assert_eq!(
            selected.get("id"),
            Some(&desen_core::value::Value::Text(format!("{MARK_ROOT}{path}").into()))
        );
        assert!(
            p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/hover")).is_none(),
            "a selected descendant has no dashed hover overlay"
        );
        leave_drawing(&mut p);
        solid_band(&p, child, 1, PURPLE);
        let before = p.engine.bounds(child).unwrap();
        let document = p.engine.state(ROOT, "document").unwrap();
        p.t += desen_core::interaction::constants::MULTI_CLICK_MS + 1.0;
        p.click(x, y);
        p.tick();
        leave_drawing(&mut p);
        assert_eq!(selected_id(&mut p).as_deref(), Some(format!("{MARK_ROOT}{path}").as_str()));
        assert_eq!(p.engine.bounds(child), Some(before), "re-click preserves even the small private body");
        assert_eq!(p.engine.state(ROOT, "document"), Some(document.clone()));
        solid_band(&p, child, 1, PURPLE);
        assert!(
            p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/selection/.corner[top-left]")).is_none()
        );
        let outside = (before.x + before.width + 11.0, before.y + before.height + 11.0);
        p.pointer(PointerPhase::Move, outside.0 as f32, outside.1 as f32);
        no_transform_cursor(&p.tick());
        p.pointer(PointerPhase::Down, x, y);
        p.tick();
        assert_eq!(
            p.engine.state(EDITOR_ROOT, "moving"),
            Some(desen_core::value::Value::None),
            "no drag preparation for {path}"
        );
        p.pointer(PointerPhase::Move, x + 30.0, y + 18.0);
        p.tick();
        assert_eq!(p.engine.bounds(child), Some(before), "{path} stays put during the gesture");
        p.pointer(PointerPhase::Up, x + 30.0, y + 18.0);
        p.tick();
        assert_eq!(p.engine.state(ROOT, "document"), Some(document), "{path} writes no source line");
    }

    select_caption(&mut p, MARK_ROOT);
    let before = p.engine.bounds(root).unwrap();
    let (x, y) = ((before.x + 220.0) as f32, (before.y + 160.0) as f32);
    p.pointer(PointerPhase::Down, x, y);
    p.pointer(PointerPhase::Move, x + 35.0, y + 20.0);
    p.tick();
    p.pointer(PointerPhase::Up, x + 35.0, y + 20.0);
    p.tick();
    let moved = p.engine.bounds(root).unwrap();
    assert!(
        (moved.x - before.x - 35.0).abs() < 0.001 && (moved.y - before.y - 20.0).abs() < 0.001,
        "the instance root remains movable"
    );
    let document = p.engine.state(ROOT, "document").unwrap();
    let desen_core::value::Value::Record(before_document) = &document else { panic!("package") };
    let templates = before_document.get("templates").unwrap().clone();
    resize_corner(&mut p, root, false, false, 30.0, 18.0);
    let resized = p.engine.bounds(root).unwrap();
    assert_eq!((resized.width, resized.height), (moved.width + 30.0, moved.height + 18.0));
    assert_eq!(selected_id(&mut p).as_deref(), Some(MARK_ROOT));

    let center = (resized.x + resized.width / 2.0, resized.y + resized.height / 2.0);
    let start = (resized.x + resized.width + 11.0, resized.y + resized.height + 11.0);
    let end = (center.0 - (start.1 - center.1), center.1 + (start.0 - center.0));
    p.pointer(PointerPhase::Move, start.0 as f32, start.1 as f32);
    assert!(
        p.tick()
            .requests
            .iter()
            .any(|r| matches!(r, desen_frame::Request::Cursor { kind: desen_frame::Cursor::Rotate, .. }))
    );
    p.pointer(PointerPhase::Down, start.0 as f32, start.1 as f32);
    p.pointer(PointerPhase::Move, end.0 as f32, end.1 as f32);
    p.tick();
    p.pointer(PointerPhase::Up, end.0 as f32, end.1 as f32);
    p.tick();
    assert_eq!(selected_id(&mut p).as_deref(), Some(MARK_ROOT));
    p.row_field("geometry.transform.rotate");
    assert_eq!(p.field_value("geometry.transform.rotate").as_deref(), Some("90deg"));
    let desen_core::value::Value::Record(after_document) = p.engine.state(ROOT, "document").unwrap() else {
        panic!("package")
    };
    assert_eq!(
        after_document.get("templates"),
        Some(&templates),
        "instance transforms leave definitions intact"
    );
}

#[test]
fn template_definition_children_remain_directly_movable() {
    let mut p = Direct::start_with(archive_with(&MARK_FILES));
    p.press(p.page_row("mark-card"));
    let root = p.drawn(MARK_TEMPLATE, MARK_TEMPLATE);
    select_caption(&mut p, MARK_TEMPLATE);
    leave_drawing(&mut p);
    solid_band(&p, root, 1, PURPLE);
    let child = p.drawn(MARK_TEMPLATE, &format!("{MARK_TEMPLATE}/label"));
    let before = p.engine.bounds(child).unwrap();
    let document = p.engine.state(ROOT, "document").unwrap();
    let (x, y) = p.center(child);
    p.pointer(PointerPhase::Down, x, y);
    p.pointer(PointerPhase::Move, x + 24.0, y + 12.0);
    p.tick();
    p.pointer(PointerPhase::Up, x + 24.0, y + 12.0);
    p.tick();
    let moved = p.engine.bounds(child).unwrap();
    assert!((moved.x - before.x - 24.0).abs() < 0.001 && (moved.y - before.y - 12.0).abs() < 0.001);
    assert_ne!(
        p.engine.state(ROOT, "document"),
        Some(document),
        "the template definition gains real geometry edits"
    );
    leave_drawing(&mut p);
    solid_band(&p, child, 1, PURPLE);
}

#[test]
fn ordinary_root_caption_and_repeated_clicks_preserve_the_outline_and_controls() {
    let mut p = Direct::start_with(archive_with(&MARK_FILES));
    p.press(p.page_row("mark-scene"));
    let root = p.drawn(PLAIN_ROOT, PLAIN_ROOT);
    let before = p.engine.bounds(root).unwrap();
    let body = ((before.x + 150.0) as f32, (before.y + 90.0) as f32);
    p.pointer(PointerPhase::Move, body.0, body.1);
    p.tick();
    assert!(p.engine.find(&format!("{EDITOR_ROOT}/.stage/workspace/hover")).is_none());
    assert!(!caption_has_color(&p, PLAIN_ROOT, BLUE));
    p.click(body.0, body.1);
    p.tick();
    assert_eq!(selected_id(&mut p), None, "an independent root is selected only through its caption");

    let (x, y) = caption_point(&p, PLAIN_ROOT);
    p.pointer(PointerPhase::Move, x, y);
    p.tick();
    solid_band(&p, root, 2, BLUE);
    assert!(caption_has_color(&p, PLAIN_ROOT, BLUE));
    for _ in 0..2 {
        select_caption(&mut p, PLAIN_ROOT);
        leave_drawing(&mut p);
        assert_eq!(selected_id(&mut p).as_deref(), Some(PLAIN_ROOT));
        solid_band(&p, root, 1, BLUE);
        assert_eq!(p.engine.bounds(root), Some(before));
        assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some("plain"));
    }
    p.click(body.0, body.1);
    p.tick();
    leave_drawing(&mut p);
    assert_eq!(selected_id(&mut p).as_deref(), Some(PLAIN_ROOT));
    solid_band(&p, root, 1, BLUE);

    let id = format!("{PLAIN_ROOT}/child");
    let child = p.drawn(PLAIN_ROOT, &id);
    let child_before = p.engine.bounds(child).unwrap();
    let document = p.engine.state(ROOT, "document").unwrap();
    for _ in 0..3 {
        p.press(child);
        leave_drawing(&mut p);
        assert_eq!(selected_id(&mut p).as_deref(), Some(id.as_str()));
        assert_eq!(p.engine.bounds(child), Some(child_before));
        assert_eq!(p.engine.state(ROOT, "document"), Some(document.clone()));
        solid_band(&p, child, 1, BLUE);
        assert_eq!(p.tree().node(NAME_FIELD).value.as_deref(), Some("child"));
    }
    resize_corner(&mut p, child, false, false, 15.0, 10.0);
    let resized = p.engine.bounds(child).unwrap();
    assert_eq!((resized.width, resized.height), (child_before.width + 15.0, child_before.height + 10.0));
    assert_eq!(p.engine.bounds(root), Some(before));
    assert_eq!(selected_id(&mut p).as_deref(), Some(id.as_str()));
    leave_drawing(&mut p);
    solid_band(&p, child, 1, BLUE);
}
