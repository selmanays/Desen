//! An independently authored layout with side panels, scrolling rows, a stage
//! and an overlay. It has no consumer package or source dependency.

use super::*;

struct Playground {
    scene: Scene,
    sidebar: NodeId,
    pages_panel: NodeId,
    layers_panel: NodeId,
    stage: NodeId,
    workspace: NodeId,
    board: NodeId,
    drawn: NodeId,
    overlay: NodeId,
    mark: NodeId,
    toolbar: NodeId,
    tools: [NodeId; 1],
    properties: NodeId,
    rows: Vec<NodeId>,
}

fn label(padding: Padding) -> Style {
    Style { padding, ..Style::DEFAULT }
}

fn build(rows: usize) -> Playground {
    let mut scene = Scene::new(1280.0, 800.0);
    let playground = scene.root(Style {
        width: SizeValue::Fill,
        height: SizeValue::Fill,
        flow: Flow::Horizontal,
        ..Style::DEFAULT
    });

    let sidebar = scene.add(playground, sized(px(240.0), SizeValue::Fill));
    let pages_panel = scene.add(sidebar, Style { gap: 2.0, padding: Padding::all(8.0), ..Style::DEFAULT });
    scene.text(pages_panel, label(Padding::axes(4.0, 8.0)), "Pages");
    for name in [
        "templates/layer-row.dsn",
        "templates/node-view.dsn",
        "templates/page-item.dsn",
        "screens/playground.dsn",
        "templates/property-row.dsn",
        "templates/tool-button.dsn",
    ] {
        scene.text(pages_panel, Style { each_group: Some(1), ..label(Padding::axes(4.0, 8.0)) }, name);
    }
    let layers_panel = scene.add(
        sidebar,
        Style {
            height: SizeValue::Fill,
            gap: 2.0,
            padding: Padding::all(8.0),
            scroll: Some(Scroll::default()),
            ..Style::DEFAULT
        },
    );
    scene.text(layers_panel, label(Padding::axes(4.0, 8.0)), "Layers");
    scene.text(layers_panel, Style { each_group: Some(2), ..label(Padding::axes(4.0, 8.0)) }, "playground");

    let stage = scene.add(
        playground,
        Style {
            width: SizeValue::Fill,
            height: SizeValue::Fill,
            flow: Flow::Overlay,
            clipping: true,
            ..Style::DEFAULT
        },
    );
    let workspace = scene.add(
        stage,
        Style {
            width: SizeValue::Fill,
            height: SizeValue::Fill,
            flow: Flow::Free,
            scroll: Some(Scroll {
                axis: ScrollAxis::Both,
                offset: Some(Point::new(-100.0, -50.0)),
                zoom: 2.0,
                zoom_min: 0.1,
                zoom_max: 8.0,
                pan_bounds: PanBounds::Unbounded,
                virtualization: false,
            }),
            ..Style::DEFAULT
        },
    );
    // node-view drawing the open page's root, here a free root with one thing.
    let board = scene.add(workspace, Style { flow: Flow::Free, ..Style::DEFAULT });
    let drawn = scene.add(
        board,
        Style {
            x: Length::px(50.0),
            y: Length::px(60.0),
            each_group: Some(3),
            ..sized(px(100.0), px(100.0))
        },
    );
    let overlay = scene.add(
        stage,
        Style { width: SizeValue::Fill, height: SizeValue::Fill, flow: Flow::Free, ..Style::DEFAULT },
    );
    // Its frame comes from `@{$selection.id}.geometry.space.bounds(self)`.
    let mark = scene
        .add(overlay, Style { x: Length::px(300.0), y: Length::px(220.0), ..sized(px(200.0), px(200.0)) });
    let toolbar = scene.add(
        stage,
        Style {
            y: Length::px(-16.0),
            alignment: Some(Align::Bottom),
            flow: Flow::Horizontal,
            gap: 4.0,
            padding: Padding::all(4.0),
            ..Style::DEFAULT
        },
    );
    let tool = |scene: &mut Scene, name: &str| {
        scene.text(
            toolbar,
            Style {
                height: px(32.0),
                padding: Padding::axes(0.0, 12.0),
                each_group: Some(4),
                ..Style::DEFAULT
            },
            name,
        )
    };
    let tools = [tool(&mut scene, "Select")];

    let properties = scene.add(
        playground,
        Style {
            width: px(320.0),
            height: SizeValue::Fill,
            gap: 4.0,
            padding: Padding::all(8.0),
            scroll: Some(Scroll { virtualization: true, ..Scroll::default() }),
            ..Style::DEFAULT
        },
    );
    scene.text(properties, label(Padding::axes(4.0, 0.0)), "Properties");
    let mut row_ids = Vec::new();
    for _ in 0..rows {
        // property-row: a name above a line input.
        let row = scene.add(
            properties,
            Style { gap: 2.0, padding: Padding::axes(4.0, 0.0), each_group: Some(5), ..Style::DEFAULT },
        );
        scene.text(row, Style::DEFAULT, "geometry.size");
        scene.text(
            row,
            Style { padding: Padding::axes(4.0, 6.0), text_input: true, ..Style::DEFAULT },
            "#0D99FF",
        );
        row_ids.push(row);
    }
    Playground {
        scene,
        sidebar,
        pages_panel,
        layers_panel,
        stage,
        workspace,
        board,
        drawn,
        overlay,
        mark,
        toolbar,
        tools,
        properties,
        rows: row_ids,
    }
}

#[test]
fn the_playground_columns_and_panels() {
    let mut p = build(400);
    let report = p.scene.run();
    assert!(!report.unsettled);
    let s = &p.scene;
    assert_rect(s.frame(p.sidebar), rect(0.0, 0.0, 240.0, 800.0));
    assert_rect(s.frame(p.stage), rect(240.0, 0.0, 720.0, 800.0));
    assert_rect(s.frame(p.properties), rect(960.0, 0.0, 320.0, 800.0));
    // Seven 28 px labels, six gaps of 2 and 8 px padding at each end.
    assert_rect(s.frame(p.pages_panel), rect(0.0, 0.0, 240.0, 224.0));
    assert_rect(s.frame(p.layers_panel), rect(0.0, 224.0, 240.0, 576.0));
}

#[test]
fn the_toolbar_is_bottom_centered_16_px_above_the_edge() {
    let mut p = build(0);
    p.scene.run();
    let s = &p.scene;
    // Tool buttons: 32 px tall, text plus 12 px padding on each side.
    assert_rect(s.frame(p.tools[0]), rect(4.0, 4.0, 72.0, 32.0));
    assert_rect(s.frame(p.toolbar), rect(320.0, 744.0, 80.0, 40.0));
    assert_rect(s.viewport(p.toolbar), rect(560.0, 744.0, 80.0, 40.0));
}

#[test]
fn the_canvas_pans_and_zooms_and_the_overlay_reads_bounds_through_it() {
    let mut p = build(0);
    p.scene.run();
    let s = &p.scene;
    let (tree, layout) = (&s.tree, &s.layout);
    assert_rect(s.frame(p.workspace), rect(0.0, 0.0, 720.0, 800.0));
    let state = layout.node(p.workspace).unwrap().scroll.unwrap();
    // `unbounded` keeps the negative offset; zoom 2 is inside 0.1..8.
    assert_eq!(state.offset, Point::new(-100.0, -50.0));
    assert_eq!(state.zoom, 2.0);
    assert_eq!(state.content_size, Size::new(720.0, 800.0));
    assert_rect(s.frame(p.board), rect(0.0, 0.0, 150.0, 160.0));

    // Hit-testing reads bounds(viewport): world (50, 60) → ((50 + 100) × 2,
    // (60 + 50) × 2) in the workspace, which sits at x 240.
    let hit = s.viewport(p.drawn);
    assert_rect(hit, rect(540.0, 220.0, 200.0, 200.0));
    assert!(hit.contains(Point::new(600.0, 300.0)));

    // The selection frame: `@{$selection.id}.geometry.space.bounds(self)` in the overlay.
    let frame = layout.bounds(tree, p.drawn, SpaceRef::Thing(p.overlay)).unwrap();
    assert_rect(frame, rect(300.0, 220.0, 200.0, 200.0));
    assert_rect(s.viewport(p.mark), hit);
}

#[test]
fn the_properties_panel_virtualizes_its_rows() {
    let mut p = build(400);
    p.scene.run();
    let s = &p.scene;
    // A row: 4 + 20 (name) + 2 + 28 (field) + 4.
    assert_rect(s.frame(p.rows[0]), rect(8.0, 40.0, 304.0, 58.0));
    let state = s.layout.node(p.properties).unwrap().scroll.unwrap();
    assert_close(state.content_size.height, 8.0 + 28.0 + 400.0 * 58.0 + 400.0 * 4.0 + 8.0);
    assert_close(state.extent.y, state.content_size.height - 800.0);
    // The window reaches one viewport below: rows up to y < 1600.
    let culled: Vec<bool> = p.rows.iter().map(|r| s.layout.node(*r).unwrap().culled).collect();
    assert!(culled[..26].iter().all(|c| !c));
    assert!(culled[26..].iter().all(|c| *c));
    assert_rect(s.frame(p.rows[399]), rect(8.0, 40.0 + 399.0 * 62.0, 304.0, 58.0));
}
