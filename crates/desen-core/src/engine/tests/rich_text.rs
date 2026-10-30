//! Styled ranges through the common layout and paint pipeline (TX5–TX7).

use super::*;
use crate::value::Record;

fn record(fields: &[(&str, Value)]) -> Value {
    let mut record = Record::new();
    for (key, value) in fields {
        record.insert((*key).into(), value.clone());
    }
    Value::record(record)
}

#[test]
fn rich_runs_change_geometry_and_paint_without_splitting_the_text() {
    let fake = Rc::new(RefCell::new(Fake::default()));
    fake.borrow_mut().add(
        1,
        None,
        &[
            ("geometry.size.width", n(200.0)),
            ("geometry.size.height", n(100.0)),
            ("content.text.value", text("aébc")),
            ("content.text.size", n(10.0)),
            (
                "content.text.run-styles",
                record(&[
                    ("bold", record(&[("size", n(30.0)), ("fill", hex(0x0000FF))])),
                    ("italic", record(&[("fill", Value::None)])),
                ]),
            ),
            (
                "content.text.runs",
                Value::list(vec![
                    record(&[
                        ("start", n(1.0)),
                        ("end", n(3.0)),
                        ("kind", sym("bold")),
                        ("size", n(20.0)),
                        ("fill", hex(0xFF0000)),
                        ("background", hex(0xFFFF00)),
                    ]),
                    record(&[
                        ("start", n(2.0)),
                        ("end", n(4.0)),
                        ("kind", sym("italic")),
                        ("decoration", sym("underline")),
                    ]),
                ]),
            ),
        ],
    );
    let (engine, out) = started(&fake, 200.0, 100.0);
    let all = frame_parts(&out);
    let painted: Vec<_> = all
        .iter()
        .filter_map(|part| match part {
            PartKind::Text(run) => Some((run.size, run.paint.clone(), run.glyphs.len())),
            _ => None,
        })
        .collect();
    assert_eq!(painted.iter().map(|(size, _, _)| *size).collect::<Vec<_>>(), [10.0, 20.0, 20.0, 10.0]);
    assert_eq!(painted.iter().map(|(_, _, count)| *count).sum::<usize>(), 4);
    assert_eq!(painted[1].1, FramePaint::Solid(rgba(0xFF0000)));
    assert_eq!(
        painted[2].1,
        FramePaint::Solid(rgba(0xFF0000)),
        "a later italic run preserves the earlier fill"
    );
    assert!(rect_fills(&all).contains(&rgba(0xFFFF00)), "run backgrounds reach the frame");
    let entry = engine.pipeline.entry_of(1).unwrap();
    let p = engine.pipeline.measurer.as_ref().unwrap().paragraph(entry.node).unwrap();
    assert_eq!(p.text(), "aébc");
    assert!(p.metrics().height > 20.0, "the tallest run sets the line box");
    let mut selected = Vec::new();
    p.selection_rects(p.grapheme_offset(1), p.grapheme_offset(3), &mut selected);
    assert_eq!(selected.len(), 1, "selection remains continuous across styled ranges");
}

#[test]
fn link_runs_activate_after_click_handlers_and_support_keyboard_and_semantics() {
    let source = "thing app\n  structure.screen: true\n  layout.flow: vertical\n  state.local: { $clicks = 0, $links = 0, $seen = \"\" }\n  state.derived: { $focused = @label.content.text.focused-run }\n\n  thing label\n    geometry.size.width: 200\n    geometry.size.height: 40\n    content.text.value: \"safe hold http\"\n    content.text.runs: [{ start: 0, end: 4, kind: link, link: \"https://example.test/\" }, { start: 5, end: 9, kind: link, link: \"mailto:test@example.test\" }, { start: 10, end: 14, kind: link, link: \"http://example.test/\" }]\n    interaction.pointer.click: [increment $clicks, if $clicks == 2 then prevent]\n    content.text.link: [increment $links, set $seen = \"{event.url}:{event.start}:{event.end}:{$clicks}\", if event.start == 5 then prevent]\n";
    use crate::base::archive::{Archive, Entry};
    let archive = Archive::from_entries(vec![
        Entry { path: "package.dsn".into(), bytes: package::MANIFEST.as_bytes().to_vec() },
        Entry { path: "screens/app.dsn".into(), bytes: source.as_bytes().to_vec() },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(result) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("a load result")
    };
    assert!(result.ok, "{:?}", result.diagnostics);
    engine.send(launch(2.0, 400.0, 300.0));
    let first = tick(&mut engine, 3.0);
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    let thing = engine.find("screens/app.dsn#app/label").unwrap();
    let id = engine.identity(thing).unwrap();
    let semantic_id = format!("{id}::text-link[0]");
    assert!(
        first
            .semantics
            .unwrap()
            .add
            .iter()
            .any(|node| node.id == semantic_id && node.role == "link" && node.name == "safe")
    );
    let (x, y) = (8.0, 10.0);
    engine.send(press(4.0, 1, PointerPhase::Move, x, y));
    let moved = tick(&mut engine, 4.1);
    assert!(
        moved.requests.iter().any(|request| matches!(request, Request::Cursor { kind: Cursor::Pointer, .. }))
    );
    engine.send(press(5.0, 2, PointerPhase::Down, x, y));
    assert_eq!(tick(&mut engine, 5.1).diagnostics.len(), 0);
    assert!(engine.input.focus.focused().is_none(), "pointer press never focuses a link run");
    engine.send(press(6.0, 3, PointerPhase::Up, x, y));
    let clicked = tick(&mut engine, 6.1);
    assert!(
        clicked
            .requests
            .iter()
            .any(|request| matches!(request, Request::OpenUrl { url } if url == "https://example.test/"))
    );
    assert_eq!(
        engine.state("screens/app.dsn#app", "seen"),
        Some(text("https://example.test/:0:4:1")),
        "link runs after the click handler"
    );
    engine.send(key(7.0, 4, "Tab", false));
    let focused = tick(&mut engine, 7.1);
    assert_eq!(engine.input.focus.focused(), Some(crate::interaction::focus::FocusTarget::Link(thing, 0)));
    assert_eq!(focused.semantics.unwrap().focus.as_deref(), Some(semantic_id.as_str()));
    assert_eq!(engine.state("screens/app.dsn#app", "focused"), Some(n(0.0)));
    engine.environment.shell = desen_frame::ShellKind::Native;
    engine.send(key(8.0, 5, "Enter", false));
    assert!(tick(&mut engine, 8.1).requests.iter().any(|request| matches!(request, Request::OpenUrl { .. })));
    engine.send(key(9.0, 6, "Tab", false));
    tick(&mut engine, 9.1);
    engine.send(key(10.0, 7, "Enter", false));
    assert!(
        !tick(&mut engine, 10.1).requests.iter().any(|request| matches!(request, Request::OpenUrl { .. })),
        "link prevent cancels the URL default"
    );
    engine.send(key(11.0, 8, "Tab", false));
    tick(&mut engine, 11.1);
    engine.send(key(12.0, 9, "Enter", false));
    assert!(
        !tick(&mut engine, 12.1).requests.iter().any(|request| matches!(request, Request::OpenUrl { .. })),
        "http links dispatch but do not open by default"
    );
    engine.send(Message {
        t: 13.0,
        body: MessageBody::Input(Input {
            id: 10,
            kind: InputKind::Assist(desen_frame::AssistInput {
                node: semantic_id,
                action: desen_frame::AssistAction::Activate,
            }),
        }),
    });
    let assist = tick(&mut engine, 13.1);
    assert_eq!(
        assist.inputs,
        [InputResult { id: 10, consumed: true, text_input: false, native_drag_ready: false }]
    );
    assert!(assist.requests.iter().any(|request| matches!(request, Request::OpenUrl { .. })));
    let links_before = engine.state("screens/app.dsn#app", "links");
    engine.send(press(14.0, 11, PointerPhase::Down, x, y));
    tick(&mut engine, 14.1);
    engine.send(press(15.0, 12, PointerPhase::Up, x, y));
    let prevented = tick(&mut engine, 15.1);
    assert_eq!(
        engine.state("screens/app.dsn#app", "links"),
        links_before,
        "click prevent suppresses link dispatch"
    );
    assert!(!prevented.requests.iter().any(|request| matches!(request, Request::OpenUrl { .. })));
}

#[test]
fn a_link_focus_reveals_its_range_in_a_larger_text_thing() {
    let app = r#"thing app
  geometry.size.width: 200
  geometry.size.height: 20
  layout.flow: vertical
  scroll.scrollable: true
  scroll.axis: vertical

  thing label
    geometry.size.width: 200
    geometry.size.height: 100
    content.text.size: 10
    content.text.value: "first\nsecond\nthird\nlast"
    content.text.runs: [{ start: 19, end: 23, kind: link, link: "https://example.com" }]
"#;
    let mut engine = package::loaded(&[
        ("package.dsn", package::MANIFEST.as_bytes()),
        ("screens/app.dsn", app.as_bytes()),
    ]);
    let label = engine.find("screens/app.dsn#app/label").unwrap();
    engine.send(key(4.0, 1, "Tab", false));
    let out = tick(&mut engine, 4.5);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(engine.focused(), Some(label));
    let laid = engine.bounds(label).unwrap();
    let node = engine.pipeline.node_of(label).unwrap();
    let paragraph = engine.pipeline.measurer.as_ref().unwrap().paragraph(node).unwrap();
    let line = paragraph.line(3).unwrap();
    assert!(laid.y < 0.0, "the final link scrolls independently of the text thing: {laid:?}");
    assert!(laid.y + line.top >= -1e-8 && laid.y + line.top + line.height <= 20.0 + 1e-8);
}

#[test]
fn a_styled_ellipsis_extends_its_background_and_decoration() {
    let fake = Rc::new(RefCell::new(Fake::default()));
    fake.borrow_mut().add(
        1,
        None,
        &[
            ("geometry.size.width", n(45.0)),
            ("geometry.size.height", n(40.0)),
            ("content.text.value", text("abcdefghij")),
            ("content.text.size", n(10.0)),
            ("content.text.wrapping", sym("off")),
            ("content.text.overflow", sym("ellipsis")),
            (
                "content.text.runs",
                Value::list(vec![record(&[
                    ("start", n(0.0)),
                    ("end", n(10.0)),
                    ("size", n(20.0)),
                    ("fill", hex(0x0000FF)),
                    ("background", hex(0xFFFF00)),
                    ("decoration", sym("underline")),
                ])]),
            ),
        ],
    );
    let (engine, out) = started(&fake, 45.0, 40.0);
    let all = frame_parts(&out);
    let text_runs: Vec<_> = all
        .iter()
        .filter_map(|part| match part {
            PartKind::Text(run) => Some(run),
            _ => None,
        })
        .collect();
    assert!(text_runs.iter().all(|run| run.size == 20.0));
    let entry = engine.pipeline.entry_of(1).unwrap();
    let p = engine.pipeline.measurer.as_ref().unwrap().paragraph(entry.node).unwrap();
    assert!(p.truncated());
    let width = p.line(0).unwrap().width;
    let background: f64 = all
        .iter()
        .filter_map(|part| match part {
            PartKind::Rect(rect) if rect.fill == Some(FramePaint::Solid(rgba(0xFFFF00))) => {
                Some(f64::from(rect.bounds.width))
            }
            _ => None,
        })
        .sum();
    assert!(
        (background - width).abs() <= 0.5,
        "background includes the ellipsis, with device snapping: {background} / {width}"
    );
    let underline: f64 = all
        .iter()
        .filter_map(|part| match part {
            PartKind::Path(path) if path.fill == Some(FramePaint::Solid(rgba(0x0000FF))) => {
                let xs: Vec<_> = path
                    .commands
                    .iter()
                    .filter_map(|command| match command {
                        desen_frame::Command::Move(p) | desen_frame::Command::Line(p) => Some(f64::from(p.x)),
                        _ => None,
                    })
                    .collect();
                Some(
                    xs.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                        - xs.iter().copied().fold(f64::INFINITY, f64::min),
                )
            }
            _ => None,
        })
        .sum();
    assert!((underline - width).abs() < 1e-5, "underline includes the ellipsis: {underline} / {width}");
}

#[test]
fn overlapping_links_activate_the_later_authored_run() {
    let fake = Rc::new(RefCell::new(Fake::default()));
    fake.borrow_mut().add(
        1,
        None,
        &[
            ("geometry.size.width", n(200.0)),
            ("geometry.size.height", n(40.0)),
            ("content.text.value", text("wide")),
            (
                "content.text.runs",
                Value::list(vec![
                    record(&[("start", n(0.0)), ("end", n(4.0)), ("link", text("https://earlier.test"))]),
                    record(&[("start", n(0.0)), ("end", n(2.0)), ("link", text("https://later.test"))]),
                ]),
            ),
        ],
    );
    let (mut engine, _) = started(&fake, 200.0, 40.0);
    engine.send(press(4.0, 1, PointerPhase::Down, 8.0, 10.0));
    tick(&mut engine, 4.1);
    engine.send(press(5.0, 2, PointerPhase::Up, 8.0, 10.0));
    let clicked = tick(&mut engine, 5.1);
    assert!(
        clicked
            .requests
            .iter()
            .any(|request| matches!(request, Request::OpenUrl { url } if url == "https://later.test"))
    );
}
