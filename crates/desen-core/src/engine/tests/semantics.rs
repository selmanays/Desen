//! The semantics tree and its diff (09 §5.9, §3.2 item 14; schema/05
//! A1–A4) against the fake scene.

use desen_frame::{SemanticsDiff, SemanticsNode};

use super::*;

/// The fake scene as a program without behavior whose things have runtime
/// identities: `#<id>`, or the one `names` gives. `clicks` lists the things
/// with an `interaction.pointer.click` handler.
///
/// A marked one also tells which things changed since a mark: `set` moves
/// the clock and notes the thing. `roles` logs every thing whose
/// `accessibility.role` was read.
#[derive(Clone)]
struct Named {
    scene: Shared,
    names: Rc<RefCell<BTreeMap<ThingId, String>>>,
    clicks: Rc<RefCell<Vec<ThingId>>>,
    marked: bool,
    clock: Rc<RefCell<u64>>,
    changed: Rc<RefCell<BTreeMap<ThingId, u64>>>,
    roles: Rc<RefCell<Vec<ThingId>>>,
}

impl Named {
    fn new(fake: &Rc<RefCell<Fake>>) -> Self {
        Named {
            scene: Shared(fake.clone()),
            names: Rc::default(),
            clicks: Rc::default(),
            marked: false,
            clock: Rc::default(),
            changed: Rc::default(),
            roles: Rc::default(),
        }
    }

    fn marked(fake: &Rc<RefCell<Fake>>) -> Self {
        Named { marked: true, ..Named::new(fake) }
    }

    fn set(&self, thing: ThingId, path: &'static str, value: Value) {
        self.scene.0.borrow_mut().set(thing, path, value);
        let mut clock = self.clock.borrow_mut();
        *clock += 1;
        self.changed.borrow_mut().insert(thing, *clock);
    }

    fn take_roles(&self) -> Vec<ThingId> {
        std::mem::take(&mut *self.roles.borrow_mut())
    }
}

impl Scene for Named {
    fn things(&mut self, out: &mut Vec<SceneThing>) {
        self.scene.things(out);
    }

    fn leaf(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> Value {
        if leaf == crate::leaf!("accessibility.role") {
            self.roles.borrow_mut().push(thing);
        }
        self.scene.leaf(geometry, thing, leaf)
    }

    fn set_readout(&mut self, geometry: &Geometry<'_>, thing: ThingId, path: &str, value: Value) -> bool {
        self.scene.set_readout(geometry, thing, path, value)
    }

    fn layout_changed(&mut self, geometry: &Geometry<'_>) -> bool {
        self.scene.layout_changed(geometry)
    }

    fn mark(&self) -> Option<u64> {
        self.marked.then(|| *self.clock.borrow())
    }

    fn unchanged_since(&self, thing: ThingId, mark: u64) -> bool {
        self.marked && self.changed.borrow().get(&thing).is_none_or(|&at| at <= mark)
    }
}

impl Program for Named {
    fn launch(&mut self, _: &Geometry<'_>, _: &Launch, _: f64) -> program::Effects {
        program::Effects::default()
    }

    fn environment(&mut self, _: &Geometry<'_>, _: &EnvironmentUpdate) {}

    fn begin_task(&mut self, _: &Geometry<'_>, _: program::TaskKind, _: f64) {}

    fn dispatch(
        &mut self,
        _: &Geometry<'_>,
        _: ThingId,
        _: &program::Event,
        _: &program::Payload,
    ) -> program::Outcome {
        program::Outcome::default()
    }

    fn enqueue(&mut self, _: &Geometry<'_>, _: ThingId, _: &program::Event, _: &program::Payload, _: bool) {}

    fn drain_emits(&mut self, _: &Geometry<'_>) -> Option<program::QueuedEvent> {
        None
    }

    fn end_task(&mut self, _: &Geometry<'_>) -> program::Effects {
        program::Effects::default()
    }

    fn set_modality(&mut self, _: &Geometry<'_>, _: desen_frame::Modality, _: f64) -> program::Effects {
        program::Effects::default()
    }

    fn write_bind(&mut self, _: &Geometry<'_>, _: ThingId, _: Leaf, _: Value) -> bool {
        false
    }

    fn take_diagnostics(&mut self) -> Vec<Diagnostic> {
        Vec::new()
    }

    fn identity(&self, thing: ThingId) -> Option<Rc<str>> {
        let name = self.names.borrow().get(&thing).cloned().unwrap_or_else(|| format!("#{thing}"));
        Some(Rc::from(name))
    }

    fn handles(&self, thing: ThingId, path: &str) -> bool {
        path == "interaction.pointer.click" && self.clicks.borrow().contains(&thing)
    }
}

fn yes() -> Value {
    Value::Boolean(true)
}

fn no() -> Value {
    Value::Boolean(false)
}

/// A root with a toolbar of two 80 × 32 buttons, a heading and a plain box
/// holding a line of text: 1 root; 2 toolbar; 3 "Add" button with 4, a
/// text inside it; 5 "Select" button, pressed; 6 heading "Properties"; 7
/// box; 8 text "Hello".
fn toolbar_scene() -> Rc<RefCell<Fake>> {
    let mut fake = Fake::default();
    fake.add(1, None, &[("geometry.size.width", sym("fill")), ("geometry.size.height", sym("fill"))]);
    fake.add(
        2,
        Some(1),
        &[
            ("layout.flow", sym("horizontal")),
            ("layout.distribution.gap", n(4.0)),
            ("accessibility.role", sym("toolbar")),
        ],
    );
    let button = |label: &str, pressed: bool| {
        vec![
            ("geometry.size.width", n(80.0)),
            ("geometry.size.height", n(32.0)),
            ("content.text.value", text(label)),
            ("interaction.focus.focusable", yes()),
            ("accessibility.role", sym("button")),
            ("accessibility.state.pressed", Value::Boolean(pressed)),
        ]
    };
    fake.add(3, Some(2), &button("Add", false));
    fake.add(4, Some(3), &[("content.text.value", text("tool"))]);
    fake.add(5, Some(2), &button("Select", true));
    fake.add(
        6,
        Some(1),
        &[("content.text.value", text("Properties")), ("accessibility.role", sym("heading"))],
    );
    fake.add(7, Some(1), &[("geometry.size.width", n(100.0)), ("geometry.size.height", n(20.0))]);
    fake.add(8, Some(7), &[("content.text.value", text("Hello"))]);
    Rc::new(RefCell::new(fake))
}

fn start(fake: &Rc<RefCell<Fake>>, density: f64) -> (Engine, Named, TickOutput) {
    let named = Named::new(fake);
    let mut engine = Engine::with_program(Box::new(named.clone()));
    let launch = Launch {
        seed: 7,
        environment: environment(400.0, 300.0, density),
        storage: Vec::new(),
        deep_link: None,
        cursors: Vec::new(),
    };
    engine.send(Message { t: 1.0, body: MessageBody::Launch(launch) });
    let out = tick(&mut engine, 2.0);
    (engine, named, out)
}

/// A frame after a message, so the scene is laid out again.
fn next(engine: &mut Engine, t: f64) -> Option<SemanticsDiff> {
    engine.send(pointer(t, t as u64, PointerPhase::Move, 399.0, 299.0));
    tick(engine, t + 0.5).semantics
}

/// Each node as (id, parent, index, role, name).
fn outline(nodes: &[SemanticsNode]) -> Vec<(&str, Option<&str>, u32, &str, &str)> {
    nodes
        .iter()
        .map(|n| (n.id.as_str(), n.parent.as_deref(), n.index, n.role.as_str(), n.name.as_str()))
        .collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn find<'d>(nodes: &'d [SemanticsNode], id: &str) -> &'d SemanticsNode {
    nodes.iter().find(|n| n.id == id).unwrap_or_else(|| panic!("no node {id} in {:#?}", outline(nodes)))
}

#[test]
fn the_first_frame_adds_every_node() {
    let fake = toolbar_scene();
    let (engine, _, out) = start(&fake, 2.0);
    let diff = out.semantics.expect("the first frame sends the tree");
    assert!(diff.update.is_empty() && diff.remove.is_empty() && diff.focus.is_none(), "{diff:#?}");
    // The root and the box are no nodes: their children go up. The text in
    // the Add button is no node either, and names it with the button's own.
    assert_eq!(
        outline(&diff.add),
        [
            ("#2", None, 0, "toolbar", ""),
            ("#3", Some("#2"), 0, "button", "Add tool"),
            ("#5", Some("#2"), 1, "button", "Select"),
            ("#6", None, 1, "heading", "Properties"),
            ("#8", None, 2, "static-text", "Hello"),
        ]
    );
    let select = find(&diff.add, "#5");
    assert_eq!(
        select.states,
        pairs(&[
            ("pressed", "true"),
            ("disabled", "false"),
            ("busy", "false"),
            ("readonly", "false"),
            ("required", "false"),
            ("current", "false"),
        ])
    );
    assert_eq!(select.actions, ["activate"]);
    assert_eq!((select.description.as_str(), select.value.as_deref(), select.protected), ("", None, false));
    assert!(select.relations.is_empty() && select.live.is_none());
    assert!(find(&diff.add, "#2").actions.is_empty(), "a toolbar is not activated");
    assert!(find(&diff.add, "#8").actions.is_empty());
    // Bounds are viewport bounds in window device px.
    let b = bounds(&engine, 5);
    let device = desen_frame::Rect::new(
        (b.x * 2.0) as f32,
        (b.y * 2.0) as f32,
        (b.width * 2.0) as f32,
        (b.height * 2.0) as f32,
    );
    assert!(b.width > 0.0 && b.height > 0.0);
    assert_eq!(select.bounds, Some(device));
}

#[test]
fn an_unmeasured_culled_descendant_keeps_its_semantics_without_a_rectangle() {
    let mut fake = Fake::default();
    fake.add(1, None, &[("geometry.size.width", sym("fill")), ("geometry.size.height", sym("fill"))]);
    fake.add(
        2,
        Some(1),
        &[
            ("geometry.size.width", n(100.0)),
            ("geometry.size.height", n(50.0)),
            ("layout.flow", sym("vertical")),
            ("scroll.scrollable", yes()),
            ("scroll.axis", sym("vertical")),
        ],
    );
    fake.add(3, Some(2), &[("geometry.size.width", n(100.0)), ("geometry.size.height", n(500.0))]);
    fake.add(
        4,
        Some(2),
        &[
            ("geometry.size.width", n(100.0)),
            ("geometry.size.height", n(30.0)),
            ("appearance.clipping", yes()),
        ],
    );
    fake.each(4, 7);
    fake.add(
        5,
        Some(4),
        &[
            ("geometry.size.width", n(100.0)),
            ("geometry.size.height", n(30.0)),
            ("content.text.value", text("A retained label")),
        ],
    );
    let fake = Rc::new(RefCell::new(fake));
    let (mut engine, _, out) = start(&fake, 1.0);
    assert!(engine.pipeline.geometry().bounds(5, Space::Viewport).is_err());
    let diff = out.semantics.expect("the mounted label remains in the tree");
    let label = find(&diff.add, "#5");
    assert_eq!((label.role.as_str(), label.name.as_str()), ("static-text", "A retained label"));
    // Debug formatting keeps this assertion compilable on the old protocol,
    // where an invented zero rectangle incorrectly occupied this field.
    assert_eq!(format!("{:?}", label.bounds), "None");

    fake.borrow_mut().set(2, "scroll.offset", pipeline::point_value(0.0, 500.0));
    let diff = next(&mut engine, 3.0).expect("scrolling measures the label");
    let label = find(&diff.update, "#5");
    assert_eq!(label.name, "A retained label");
    let measured = bounds(&engine, 5);
    let expected = desen_frame::Rect::new(
        measured.x as f32,
        measured.y as f32,
        measured.width as f32,
        measured.height as f32,
    );
    assert_eq!(format!("{:?}", label.bounds), format!("Some({expected:?})"));
}

#[test]
fn a_changed_node_sends_one_update_and_a_quiet_frame_nothing() {
    let fake = toolbar_scene();
    let (mut engine, _, _) = start(&fake, 1.0);
    assert_eq!(tick(&mut engine, 3.0).semantics, None, "nothing changed");
    assert_eq!(next(&mut engine, 4.0), None, "a frame that lays out the same tree");
    fake.borrow_mut().set(3, "accessibility.state.pressed", yes());
    let diff = next(&mut engine, 5.0).expect("the Add button changed");
    assert!(diff.add.is_empty() && diff.remove.is_empty(), "{diff:#?}");
    // An update carries every field of the node.
    assert_eq!(outline(&diff.update), [("#3", Some("#2"), 0, "button", "Add tool")]);
    let add = &diff.update[0];
    assert_eq!(add.states.first(), Some(&("pressed".to_string(), "true".to_string())));
    assert_eq!(add.actions, ["activate"]);
    assert!(add.bounds.is_some_and(|b| b.width > 0.0));
    assert_eq!(next(&mut engine, 6.0), None);
    // A name change of a text inside the button is the button's update.
    fake.borrow_mut().set(4, "content.text.value", text("thing"));
    let diff = next(&mut engine, 7.0).expect("the Add button's name changed");
    assert_eq!(outline(&diff.update), [("#3", Some("#2"), 0, "button", "Add thing")]);
    // Disabling the toolbar disables its buttons: they are no longer
    // focusable, but stay activatable buttons.
    fake.borrow_mut().set(2, "existence.enabled", no());
    let diff = next(&mut engine, 8.0).expect("the buttons are disabled");
    let ids: Vec<&str> = diff.update.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["#2", "#3", "#5"]);
    for node in &diff.update {
        assert!(node.states.contains(&("disabled".to_string(), "true".to_string())), "{node:#?}");
    }
    assert_eq!(find(&diff.update, "#5").actions, ["activate"]);
}

#[test]
fn removed_and_hidden_things_send_their_topmost_node() {
    let fake = toolbar_scene();
    let (mut engine, _, _) = start(&fake, 1.0);
    // The toolbar unmounts with its buttons: only its own node is removed.
    fake.borrow_mut().things.retain(|t| ![2, 3, 4, 5].contains(&t.id));
    let diff = next(&mut engine, 3.0).expect("the toolbar left");
    assert_eq!(diff.remove, ["#2"]);
    assert!(diff.add.is_empty(), "{diff:#?}");
    // The heading and the text moved up: their index and bounds changed.
    assert_eq!(
        outline(&diff.update),
        [("#6", None, 0, "heading", "Properties"), ("#8", None, 1, "static-text", "Hello")]
    );
    // A hidden thing leaves the tree with its subtree.
    fake.borrow_mut().set(7, "accessibility.semantics.hidden", yes());
    let diff = next(&mut engine, 4.0).expect("the box is hidden");
    assert_eq!(diff.remove, ["#8"]);
    assert!(diff.add.is_empty() && diff.update.is_empty(), "{diff:#?}");
    // So does an invisible one.
    fake.borrow_mut().set(6, "existence.visible", no());
    let diff = next(&mut engine, 5.0).expect("the heading is invisible");
    assert_eq!(diff.remove, ["#6"]);
    // Shown again, it comes back.
    fake.borrow_mut().set(6, "existence.visible", yes());
    let diff = next(&mut engine, 6.0).expect("the heading is back");
    assert_eq!(outline(&diff.add), [("#6", None, 0, "heading", "Properties")]);
}

#[test]
fn a_node_whose_parent_goes_is_moved_before_the_removal() {
    let fake = toolbar_scene();
    let (mut engine, _, _) = start(&fake, 1.0);
    // Without its role the toolbar is no node; its buttons go to the root.
    fake.borrow_mut().set(2, "accessibility.role", Value::None);
    let diff = next(&mut engine, 3.0).expect("the toolbar is no node");
    assert_eq!(diff.remove, ["#2"]);
    assert_eq!(
        outline(&diff.update),
        [
            ("#3", None, 0, "button", "Add tool"),
            ("#5", None, 1, "button", "Select"),
            ("#6", None, 2, "heading", "Properties"),
            ("#8", None, 3, "static-text", "Hello"),
        ]
    );
}

#[test]
fn names_come_from_the_first_source_that_gives_one() {
    let mut fake = Fake::default();
    fake.add(1, None, &[("geometry.size.width", sym("fill")), ("geometry.size.height", sym("fill"))]);
    // The label wins over the content.
    fake.add(
        2,
        Some(1),
        &[
            ("content.text.value", text("×")),
            ("accessibility.role", sym("button")),
            ("accessibility.label", text("Close")),
        ],
    );
    // A heading reads its subtree in reading order; its texts stay nodes.
    fake.add(3, Some(1), &[("accessibility.role", sym("heading"))]);
    fake.add(4, Some(3), &[("content.text.value", text("world")), ("accessibility.reading-order", n(1.0))]);
    fake.add(5, Some(3), &[("content.text.value", text("Hello"))]);
    // A search input is named by its placeholder.
    fake.add(
        6,
        Some(1),
        &[
            ("input.type", sym("line")),
            ("input.keyboard-type", sym("search")),
            ("input.placeholder", text("Search")),
        ],
    );
    // An input that only displays is static text named by its value.
    fake.add(
        7,
        Some(1),
        &[("input.type", sym("line")), ("input.editable", no()), ("input.value", text("Read me"))],
    );
    // A secure entry is protected: its node carries no value.
    fake.add(
        8,
        Some(1),
        &[
            ("input.type", sym("line")),
            ("input.secure-entry", yes()),
            ("input.value", text("hunter2")),
            ("accessibility.label", text("Password")),
        ],
    );
    // A focusable thing without a role is a group; a blank label names
    // nothing.
    fake.add(9, Some(1), &[("interaction.focus.focusable", yes()), ("accessibility.label", text("  "))]);
    // Text with a click handler can be activated.
    fake.add(10, Some(1), &[("content.text.value", text("More"))]);
    let fake = Rc::new(RefCell::new(fake));
    let named = Named::new(&fake);
    named.clicks.borrow_mut().push(10);
    let mut engine = Engine::with_program(Box::new(named));
    engine.send(launch(1.0, 400.0, 300.0));
    let diff = tick(&mut engine, 2.0).semantics.expect("the tree");
    assert_eq!(
        outline(&diff.add),
        [
            ("#2", None, 0, "button", "Close"),
            ("#3", None, 1, "heading", "Hello world"),
            ("#5", Some("#3"), 0, "static-text", "Hello"),
            ("#4", Some("#3"), 1, "static-text", "world"),
            ("#6", None, 2, "searchbox", "Search"),
            ("#7", None, 3, "static-text", "Read me"),
            ("#8", None, 4, "textbox", "Password"),
            ("#9", None, 5, "group", ""),
            ("#10", None, 6, "static-text", "More"),
        ]
    );
    let search = find(&diff.add, "#6");
    assert_eq!(
        (search.value.as_deref(), search.actions.as_slice()),
        (Some(""), ["activate".to_string()].as_slice())
    );
    assert_eq!(find(&diff.add, "#7").value.as_deref(), Some("Read me"));
    assert!(find(&diff.add, "#7").actions.is_empty(), "an input that only displays is not focusable");
    let password = find(&diff.add, "#8");
    assert_eq!((password.value.as_deref(), password.protected), (None, true));
    assert_eq!(find(&diff.add, "#9").actions, ["activate"], "focusable");
    assert_eq!(find(&diff.add, "#10").actions, ["activate"], "clickable");
    assert!(find(&diff.add, "#5").actions.is_empty());
}

#[test]
fn the_focus_is_sent_and_a_modal_hides_the_rest() {
    let fake = toolbar_scene();
    let (mut engine, _, _) = start(&fake, 1.0);
    engine.send(key(3.0, 1, "Tab", false));
    let diff = tick(&mut engine, 3.5).semantics.expect("the focus moved");
    assert_eq!(engine.focused(), Some(3));
    assert_eq!(diff.focus.as_deref(), Some("#3"));
    assert!(diff.add.is_empty() && diff.update.is_empty() && diff.remove.is_empty(), "{diff:#?}");
    // The most recently mounted modal that shows holds the whole tree.
    fake.borrow_mut().set(7, "accessibility.semantics.modal", yes());
    let diff = next(&mut engine, 4.0).expect("the box is modal");
    assert_eq!(diff.remove, ["#2", "#6"]);
    assert_eq!(outline(&diff.update), [("#8", None, 0, "static-text", "Hello")]);
    assert_eq!(diff.focus, None, "the focused button is outside the modal");
    // An invisible modal hides nothing.
    fake.borrow_mut().set(7, "existence.visible", no());
    let diff = next(&mut engine, 5.0).expect("the modal is invisible");
    assert_eq!(diff.remove, ["#8"]);
    let added: Vec<&str> = diff.add.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(added, ["#2", "#3", "#5", "#6"]);
    assert_eq!(diff.focus.as_deref(), Some("#3"));
}

#[test]
fn a_remounted_thing_with_the_same_identity_is_the_same_node() {
    let fake = toolbar_scene();
    let (mut engine, named, _) = start(&fake, 1.0);
    // Thing 6 unmounts and thing 9 mounts in its place with its identity.
    for thing in fake.borrow_mut().things.iter_mut().filter(|t| t.id == 6) {
        thing.id = 9;
    }
    named.names.borrow_mut().insert(9, "#6".to_string());
    assert_eq!(next(&mut engine, 3.0), None, "the same node with the same fields");
    fake.borrow_mut().set(9, "content.text.value", text("Layers"));
    let diff = next(&mut engine, 4.0).expect("the heading's name changed");
    assert!(diff.add.is_empty() && diff.remove.is_empty(), "{diff:#?}");
    assert_eq!(outline(&diff.update), [("#6", None, 1, "heading", "Layers")]);
}

#[test]
fn a_scene_without_identities_has_no_semantics() {
    let fake = toolbar_scene();
    let (_, out) = started(&fake, 400.0, 300.0);
    assert!(out.frame.is_some());
    assert_eq!(out.semantics, None);
}

#[test]
fn only_things_changed_since_the_last_walk_are_read_again() {
    let fake = toolbar_scene();
    let named = Named::marked(&fake);
    let mut engine = Engine::with_program(Box::new(named.clone()));
    engine.send(launch(1.0, 400.0, 300.0));
    assert!(tick(&mut engine, 2.0).semantics.is_some());
    assert_eq!(named.take_roles(), [1, 2, 3, 4, 5, 6, 7, 8], "every thing is read once");
    assert_eq!(next(&mut engine, 3.0), None);
    assert_eq!(named.take_roles(), [], "nothing changed: every read is kept");
    named.set(3, "accessibility.state.pressed", yes());
    let diff = next(&mut engine, 4.0).expect("the Add button changed");
    assert_eq!(named.take_roles(), [3], "only the changed thing is read again");
    assert_eq!(outline(&diff.update), [("#3", Some("#2"), 0, "button", "Add tool")]);
    assert_eq!(diff.update[0].states.first(), Some(&("pressed".to_string(), "true".to_string())));
}
