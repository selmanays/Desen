//! Representative rows of every domain file, field by field, and the lookups.

use super::*;

fn get(path: &str) -> &'static SchemaEntry {
    entry(path).unwrap_or_else(|| panic!("no entry for {path}"))
}

/// An entry with every column at its empty value; tests override the rest.
fn empty(path: &'static str, class: Class, order: u16) -> SchemaEntry {
    SchemaEntry {
        path,
        class,
        ty: None,
        default: "none",
        is_static: false,
        bind: Bind::No,
        shorthand: None,
        covers: &[],
        composite: &[],
        activators: &[],
        alternatives: &[],
        runtime: Runtime::No,
        animatable: false,
        frame: false,
        layout: false,
        range: None,
        key: None,
        arguments: &[],
        payload: None,
        bubbles: false,
        builtins: &[],
        activation: Activation::No,
        conventions: &[],
        gesture: false,
        permission: None,
        env: false,
        syntax: None,
        options: "—",
        tokens: false,
        since: "1.0",
        order,
        meaning: "",
    }
}

// ------------------------------------------------ schema/01 geometry, layout

#[test]
fn mode_group_row() {
    let e = get("geometry.position");
    assert_eq!(
        *e,
        SchemaEntry {
            ty: Some("relative | absolute | fixed | sticky"),
            default: "relative",
            alternatives: &["relative", "absolute", "fixed", "sticky"],
            runtime: Runtime::Resolved,
            options: "enum relative, absolute, fixed, sticky",
            meaning: "ordinary children: `x`, `y`, `z`, `anchor`, `alignment`. Reads the chosen symbol. Rule G1.",
            ..empty("geometry.position", Class::ModeGroup, 1)
        }
    );
}

#[test]
fn alias_row_covers_in_schema_order() {
    let e = get("layout.distribution.padding.horizontal");
    assert_eq!(
        *e,
        SchemaEntry {
            shorthand: Some("length"),
            // The tag writes `start`, `end`; covers follow data.schema order.
            covers: &["layout.distribution.padding.end", "layout.distribution.padding.start"],
            animatable: true,
            options: "token length",
            tokens: true,
            ..empty("layout.distribution.padding.horizontal", Class::Alias, 1)
        }
    );
    assert_eq!(get("layout.distribution.padding.start").range, Some("px, ≥ 0"));
}

#[test]
fn parameterized_readout_row() {
    let e = get("geometry.space.bounds");
    assert_eq!(
        *e,
        SchemaEntry {
            ty: Some("(space: SpaceRef) → Rect"),
            default: "{ x: 0, y: 0, width: 0, height: 0 }",
            runtime: Runtime::Resolved,
            layout: true,
            options: "read; space: enum screen, viewport, world, local or things",
            meaning: "The settled border box in that space, or its bounding box when transformed. It excludes \
                      shadows, outside borders and overflowing children.",
            ..empty("geometry.space.bounds", Class::Readout, 6)
        }
    );
    assert_eq!(
        get("geometry.space.convert").ty,
        Some(
            "(value: Point, from: SpaceRef, to: SpaceRef) → Point; (value: Rect, from: SpaceRef, to: SpaceRef) → Rect"
        )
    );
}

#[test]
fn leaf_rows() {
    let visible = get("existence.visible");
    assert_eq!((visible.runtime, visible.animatable, visible.default), (Runtime::Effective, false, "true"));
    let x = get("geometry.position.x");
    assert!(x.frame && x.animatable && x.tokens);
    assert_eq!((x.options, x.order), ("token ±length", 1));
    assert_eq!(get("layout.flow.grid.columns").range, Some("integer ≥ 1"));
    // "`range` as for `columns`".
    assert_eq!(get("layout.flow.grid.rows").range, Some("integer ≥ 1"));
    assert_eq!(get("geometry.size.aspect-ratio").range, Some("> 0"));
    let fill = get("geometry.size.fill");
    assert_eq!((fill.class, fill.ty, fill.default), (Class::Value, Some("length | fill | fit"), "none"));
}

#[test]
fn shorthand_covers_resolve_from_the_parent() {
    assert_eq!(get("geometry.size.min").covers, ["geometry.size.min.width", "geometry.size.min.height"]);
    assert_eq!(get("geometry.transform.rotate").covers, ["geometry.transform.rotate.z"]);
    assert_eq!(get("geometry.position.anchor").activators, ["geometry.position.anchor.to"]);
}

// --------------------------------------------- schema/02 appearance, content

#[test]
fn composite_group_row() {
    let e = get("appearance.border");
    assert_eq!(
        *e,
        SchemaEntry {
            covers: &[
                "appearance.border.width.top",
                "appearance.border.width.end",
                "appearance.border.width.bottom",
                "appearance.border.width.start",
                "appearance.border.color",
                "appearance.border.style",
            ],
            composite: &["width", "color", "style"],
            options: "token",
            tokens: true,
            meaning: "A stroke along the box edge (PA4).",
            ..empty("appearance.border", Class::Group, 2)
        }
    );
    assert_eq!(get("content.text").covers.len(), 5);
}

/// schema/00 §14 item 5 and §7.3: px rows are `length`, the typography
/// composite carries tracking and `motion.transition` is a composite.
#[test]
fn px_rows_are_lengths_and_composites_are_complete() {
    for path in ["content.text.size", "appearance.effect.blur", "appearance.effect.backdrop-blur"] {
        let e = get(path);
        assert_eq!(e.ty, Some("length"), "{path}");
        assert_eq!(e.range, Some("px, ≥ 0"), "{path}");
        assert_eq!(e.options, "token length", "{path}");
    }
    assert_eq!(get("content.text").composite, ["font", "weight", "size", "line-height", "tracking"]);
    let transition = get("motion.transition");
    assert_eq!(transition.composite, ["duration", "delay", "easing"]);
    assert!(transition.tokens);
    assert_eq!(transition.options, "token");
    assert_eq!(
        transition.covers,
        ["motion.transition.duration", "motion.transition.delay", "motion.transition.easing"]
    );
    assert!(get("motion.transition.easing").tokens);
    assert!(get("navigation.transition.easing").tokens);
}

#[test]
fn handler_row_with_payload() {
    let e = get("content.text.link");
    assert_eq!(
        *e,
        SchemaEntry {
            ty: Some("action | list<action>"),
            payload: Some("{ url: text, start: number, end: number }"),
            bubbles: true,
            builtins: &["`open url` for `https`, `mailto` and `tel`"],
            activation: Activation::Yes,
            options: "actions",
            meaning: "A link run was activated (TX12).",
            ..empty("content.text.link", Class::Handler, 22)
        }
    );
    assert!(e.is_event());
}

#[test]
fn bind_leaf_row() {
    let e = get("content.video.time");
    assert_eq!(
        *e,
        SchemaEntry {
            ty: Some("duration"),
            default: "0ms",
            bind: Bind::Edge,
            runtime: Runtime::Resolved,
            options: "token duration; lvalue duration",
            tokens: true,
            range: Some("≥ 0ms"),
            meaning: "clamped to `0ms..duration` once the duration is known. The playback position (ME5).",
            ..empty("content.video.time", Class::Leaf, 3)
        }
    );
}

#[test]
fn media_and_text_rows() {
    let selection = get("content.text.selection");
    assert_eq!(
        (selection.shorthand, selection.covers),
        (Some("boolean"), &["content.text.selection.enabled"][..])
    );
    assert!(selection.activators.is_empty());
    assert_eq!(get("content.vector").activators, ["content.vector.source", "content.vector.path"]);
    assert_eq!(get("content.image.crop").range, Some("every field 0..1"));
    assert_eq!(get("content.text.runs").conventions, ["C18"]);
    assert_eq!(get("content.video.rate").range, Some("0.25..4"));
}

// --------------------------------------------- schema/03 interaction, input

#[test]
fn event_with_filter_arguments() {
    let e = get("interaction.pointer.press");
    assert_eq!(
        e.arguments,
        [SchemaArgument { name: "button", ty: "PointerButton?", default: "primary", required: false }]
    );
    assert_eq!(
        e.payload,
        Some(
            "{ position: (space: SpaceRef) → Point, button: PointerButton, type: PointerType, pressure: number, \
             modifiers: Modifiers, target: thing, over: thing?, count: number }"
        )
    );
    assert_eq!((e.bubbles, e.activation, e.key), (true, Activation::Yes, None));
    assert_eq!(e.builtins.len(), 3);
    assert_eq!(e.options, "key enum primary, secondary, middle, back, forward or none; actions");
    let key = get("interaction.keyboard.key");
    assert_eq!(
        key.arguments,
        [
            SchemaArgument { name: "name", ty: "text?", default: "none", required: false },
            SchemaArgument { name: "phase", ty: "press | release", default: "press", required: false },
        ]
    );
    // The activation clause differs by phase; it stays in the meaning.
    assert_eq!(key.activation, Activation::No);
    assert!(key.meaning.contains("activation: yes for press"));
    let shortcut = get("interaction.keyboard.shortcut");
    assert_eq!(
        shortcut.arguments,
        [SchemaArgument { name: "chord", ty: "text", default: "none", required: true }]
    );
    // "payload …, as in `click`".
    assert_eq!(get("interaction.pointer.double-click").payload, get("interaction.pointer.click").payload);
    assert_eq!(get("interaction.pointer.release").activation, Activation::MatchingPress);
}

#[test]
fn held_bind_leaf_and_behavior_group_rows() {
    let zoom = get("scroll.zoom.value");
    assert_eq!((zoom.bind, zoom.animatable, zoom.default), (Bind::Held, false, "1"));
    assert_eq!(zoom.options, "steps 0.25, 0.5, 1, 2, 4; lvalue number; token number");
    let draggable = get("manipulation.draggable");
    assert_eq!(
        *draggable,
        SchemaEntry {
            shorthand: Some("(move | copy | link)?"),
            covers: &["manipulation.draggable.effect"],
            activators: &["manipulation.draggable.effect"],
            conventions: &["C10"],
            options: "enum move, copy, link",
            meaning: "Drag and drop from this thing, carrying `manipulation.payload` (M2). Never moves \
                      the thing. `manipulation.draggable.axis` and `.bounds` are D2102; the fix-it goes to \
                      `manipulation.movable.axis` and `.bounds`.",
            ..empty("manipulation.draggable", Class::Group, 1)
        }
    );
    assert_eq!(get("interaction.cursor").alternatives.len(), 27);
    assert_eq!(get("interaction.cursor").runtime, Runtime::Effective);
    assert_eq!(get("manipulation.rotatable.step").range, Some("> 0deg"));
}

// ---------------------------------------- schema/04 state, logic, data, …

#[test]
fn declaration_row() {
    let e = get("state.local");
    assert_eq!(e.ty, Some("declarations"));
    assert_eq!(e.syntax, Some("$n [: T] [= e]"));
    assert_eq!(get("events.custom").ty, Some("event-declarations"));
    assert_eq!(get("structure.parameters").syntax, Some("$n: T [range \"R\"] [= c]"));
}

#[test]
fn function_rows_take_signatures_from_spec_05() {
    let min = get("logic.functions.math.min");
    assert_eq!(
        *min,
        SchemaEntry {
            ty: Some("(a: N, b: N, …) → N; (xs: list<N>) → N?"),
            options: "call",
            meaning: "The smallest of its arguments or of a list.",
            ..empty("logic.functions.math.min", Class::Function, 5)
        }
    );
    let parse = get("logic.functions.text.parse");
    assert!(parse.env);
    assert_eq!(parse.ty.map(|t| t.split("; (").count()), Some(7));
    assert!(!get("logic.functions.text.highlight").env);
}

#[test]
fn keyed_handler_rows() {
    let on = get("events.on");
    assert_eq!((on.key, on.bubbles, on.activation), (Some(".<custom-event>"), true, Activation::Inherit));
    // "payload: the declared record, or none" depends on the declaration.
    assert_eq!(on.payload, None);
    let response = get("network.response");
    assert_eq!(response.key, Some("(<handle>)"));
    assert_eq!(response.payload, Some("{ status: success | error | cancelled, result: T?, error: Error? }"));
    assert_eq!(get("logic.when").key, Some("(<condition>[, changes])"));
}

#[test]
fn static_leaf_and_construct_rows() {
    let route = get("navigation.route");
    assert!(route.is_static && !route.animatable);
    assert_eq!(route.conventions, ["C22"]);
    let compare = get("logic.compare");
    assert_eq!((compare.syntax, compare.meaning), (Some("op binary"), "Comparison and membership → [L05]."));
    assert_eq!(get("state.history.undo").syntax, Some("the `undo $n` action; `op undo`"));
    assert_eq!(get("state.history.clear").syntax, Some("the `clear-history $n` action; `op clear-history`"));
    assert_eq!(get("data.pagination").activators, ["data.pagination.source"]);
    assert_eq!(get("state.mode").runtime, Runtime::Effective);
    // schema/04 "Okuma": no leaf of domains 11–17 is animatable.
    assert!(!get("navigation.transition.duration").animatable);
}

// ----------------------------- schema/05 motion, responsive, …, structure

#[test]
fn request_row() {
    let e = get("system.camera.capture");
    assert_eq!(
        *e,
        SchemaEntry {
            ty: Some("(kind: photo | video = photo) → file"),
            gesture: true,
            permission: Some("camera"),
            options: "params kind: enum photo, video",
            meaning: "Opens the platform's camera screen and returns the captured photo or video.",
            ..empty("system.camera.capture", Class::Request, 1)
        }
    );
}

#[test]
fn structure_rows() {
    let screen = get("structure.screen");
    assert_eq!(
        (screen.is_static, screen.runtime, screen.ty, screen.default),
        (true, Runtime::Resolved, Some("boolean"), "false")
    );
    let example = get("structure.example");
    assert_eq!(
        (example.is_static, example.runtime, example.ty),
        (true, Runtime::No, Some("map<any> | list<desen::Example>"))
    );
    let each = get("structure.each");
    assert_eq!((each.class, each.ty, each.order), (Class::Construct, Some("repeat"), 8));
    let children = get("structure.children");
    assert_eq!((children.ty, children.runtime), (Some("list<thing>"), Runtime::Resolved));
    let slot = get("structure.slot");
    assert_eq!(
        (slot.is_static, slot.shorthand, slot.covers),
        (true, Some("symbol?"), &["structure.slot.placeholder"][..])
    );
    assert_eq!(get("identity.name").ty, Some("text"));
}

#[test]
fn motion_and_lifecycle_rows() {
    assert_eq!(
        get("motion.animation").activators,
        ["motion.animation.from", "motion.animation.to", "motion.keyframes"]
    );
    assert!(!get("motion.transition.duration").animatable);
    assert_eq!(get("motion.duration").syntax.map(|s| s.starts_with("realized by: ")), Some(true));
    let suspend = get("lifecycle.suspend");
    assert_eq!(suspend.key, None);
    assert_eq!(
        suspend.arguments,
        [SchemaArgument { name: "phase", ty: "start | end", default: "start", required: false }]
    );
    assert_eq!((suspend.payload, suspend.activation), (None, Activation::Inherit));
    assert_eq!(get("responsive.viewport.width").default, "1280");
    assert_eq!(get("responsive.preference.time-zone").default, "\"UTC\"");
}

// ------------------------------------------------------------------ lookups

#[test]
fn domains_come_in_ontology_order() {
    let names: Vec<&str> = domains().map(|d| d.path).collect();
    assert_eq!(names.len(), 23);
    assert_eq!(names.first(), Some(&"identity"));
    assert_eq!(names.last(), Some(&"structure"));
    assert_eq!(domain(15).map(|d| d.path), Some("data"));
    assert_eq!(domain_of("interaction.pointer.click").map(|d| d.order), Some(7));
    assert_eq!(get("scroll.zoom.value").domain(), 9);
    assert_eq!(domain_of("nothing.here"), None);
}

#[test]
fn an_entry_comes_right_before_its_subtree() {
    let group = order_key("layout.distribution.padding").unwrap();
    let leaf = order_key("layout.distribution.padding.start").unwrap();
    assert!(group < leaf);
    assert!(order_key("identity.id").unwrap() < order_key("layout.flow").unwrap());
    assert!(order_key("state.local").unwrap() < order_key("structure.instance").unwrap());
    assert_eq!(sort_key("layout.distribution.padding.start"), Some(&[4u16, 3, 2, 6][..]));
    assert_eq!(paths().first(), Some(&"identity"));
    assert_eq!(paths().len(), entries().len());
}

#[test]
fn unknown_paths_have_no_entry() {
    assert_eq!(order_key("appearance.nothing"), None);
    assert_eq!(sort_key("appearance.nothing"), None);
    assert!(entry("").is_none() && entry("layout.distribution.padding.left").is_none());
    assert_eq!(children("appearance.nothing").count(), 0);
}

#[test]
fn children_are_direct_and_ordered() {
    let names: Vec<&str> = children("layout.distribution.padding").map(|c| c.name()).collect();
    assert_eq!(names, ["horizontal", "vertical", "top", "end", "bottom", "start"]);
    let position: Vec<&str> = children("geometry.position").map(|c| c.name()).collect();
    assert_eq!(position, ["x", "y", "z", "relative", "absolute", "fixed", "sticky", "anchor", "alignment"]);
    assert_eq!(children("geometry.position.x").count(), 0);
    assert_eq!(children("").count(), 23);
}

#[test]
fn handler_keys_resolve_to_their_entry() {
    let path = |key: &str| handler_for_key(key).map(|(e, rest)| (e.path, rest.to_string()));
    assert_eq!(path("interaction.pointer.click"), Some(("interaction.pointer.click", String::new())));
    assert_eq!(
        path("interaction.keyboard.key(\"Enter\", press)"),
        Some(("interaction.keyboard.key", "(\"Enter\", press)".into()))
    );
    assert_eq!(path("events.on.submit"), Some(("events.on", ".submit".into())));
    assert_eq!(
        path("events.listen.list.interaction.pointer.press"),
        Some(("events.listen", ".list.interaction.pointer.press".into()))
    );
    assert_eq!(path("logic.when($count > 9)"), Some(("logic.when", "($count > 9)".into())));
    assert_eq!(path("network.response($picking)"), Some(("network.response", "($picking)".into())));
    assert_eq!(path("geometry.position.x"), None);
    assert_eq!(path("interaction.pointer.click.more"), None);
    assert_eq!(path(""), None);
}

#[test]
fn readouts_functions_and_requests() {
    assert_eq!(readout("scroll.extent").map(|e| e.layout), Some(true));
    assert!(readout("scroll.offset").is_none());
    assert_eq!(function("format-number").map(|e| e.path), Some("logic.functions.text.format-number"));
    assert_eq!(function("tree-insert").map(|e| e.path), Some("logic.functions.data.tree-insert"));
    assert!(function("nothing").is_none() && function("math").is_none());
    assert_eq!(functions().count(), entries().iter().filter(|e| e.class == Class::Function).count());
    assert_eq!(request("system.file.save").map(|e| e.gesture), Some(true));
    assert!(request("system.window.focused").is_none());
    assert_eq!(handler("input.commit").map(|e| e.activation), Some(Activation::Inherit));
}

// -------------------------------------------------------------------- leaves

#[test]
fn every_leaf_and_mode_group_has_a_leaf_id() {
    let leaves: Vec<Leaf> = Leaf::all().collect();
    let expected = entries().iter().filter(|e| matches!(e.class, Class::Leaf | Class::ModeGroup)).count();
    assert_eq!(leaves.len(), expected);
    assert!(leaves.windows(2).all(|w| w[0] < w[1]), "in ontology order");
    for leaf in leaves {
        assert_eq!(Leaf::of(leaf.path()), Some(leaf), "{}", leaf.path());
        assert_eq!(leaf.entry().map(|e| e.path), Some(leaf.path()));
        assert_eq!(order_key(leaf.path()).map(|k| k as usize), Some(leaf.index()));
        assert_eq!(leaf.is_bind(), leaf.entry().is_some_and(|e| e.bind != Bind::No));
    }
}

#[test]
fn only_leaves_and_mode_groups_have_a_leaf_id() {
    assert!(Leaf::of("layout.flow").is_some(), "a mode group");
    assert!(Leaf::of("layout.distribution.padding").is_none(), "a group");
    assert!(Leaf::of("layout.distribution.padding.horizontal").is_none(), "an alias");
    assert!(Leaf::of("scroll.extent").is_none(), "a readout");
    assert!(Leaf::of("interaction.pointer.click").is_none(), "a handler");
    assert!(Leaf::of("layout.distribution.padding.left").is_none(), "unknown");
    assert!(Leaf::of("").is_none());
}

#[test]
fn the_leaf_macro_finds_its_leaf_when_compiling() {
    const FLOW: Leaf = crate::leaf!("layout.flow");
    assert_eq!(Some(FLOW), Leaf::of("layout.flow"));
    assert_eq!(crate::leaf!("identity.id").path(), "identity.id");
    assert_eq!(crate::leaf!("accessibility.semantics.language").path(), "accessibility.semantics.language");
    assert!(crate::leaf!("scroll.offset").is_bind());
    assert!(!crate::leaf!("scroll.scrollable").is_bind());
}

/// What a shorthand or an alias covers is leaves only: property lines and
/// spread keys carry them as `Leaf`s.
#[test]
fn covers_name_leaves_only() {
    for e in entries() {
        for path in e.covers {
            assert!(Leaf::of(path).is_some(), "{} covers {path}", e.path);
        }
    }
}

/// Short function names are unique across groups (05 §14.1), so the index
/// by name finds each function's own entry, comparing a few names, not
/// every one.
#[test]
fn every_function_is_found_by_its_short_name() {
    let all: Vec<&SchemaEntry> = functions().collect();
    assert!(all.len() > 100, "{} functions", all.len());
    let bound = usize::BITS - all.len().leading_zeros() + 1;
    for entry in &all {
        let before = FUNCTION_PROBES.with(std::cell::Cell::get);
        let found = function(entry.name()).unwrap_or_else(|| panic!("{} is not found", entry.name()));
        let probes = FUNCTION_PROBES.with(std::cell::Cell::get) - before;
        assert!(std::ptr::eq(found, *entry), "{} finds {}", entry.name(), found.path);
        assert!(probes <= bound as usize, "{} compared {probes} names", entry.name());
    }
    let mut names: Vec<&str> = all.iter().map(|entry| entry.name()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), all.len(), "short names are unique");
    assert!(function("no-such-function").is_none());
}
