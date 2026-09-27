//! A fake scene with fixed leaf values, and the playground's panels built
//! from it (screens/playground.dsn without the runtime).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use desen_core::engine::scene::{Geometry, Scene, SceneThing, ThingId};
use desen_core::schema::Leaf;
use desen_core::value::{Color, Value};

pub fn sym(name: &str) -> Value {
    Value::Symbol(Rc::from(name))
}

pub fn text(value: &str) -> Value {
    Value::Text(Rc::from(value))
}

pub fn n(x: f64) -> Value {
    Value::Number(x)
}

pub fn hex(rgb: u32) -> Value {
    Value::Color(Color { r: (rgb >> 16) as u8, g: (rgb >> 8) as u8, b: rgb as u8, a: 255 })
}

/// A `desen::Point` value.
pub fn point(x: f64, y: f64) -> Value {
    let fields = [(Rc::from("x"), n(x)), (Rc::from("y"), n(y))];
    Value::Record(Rc::new(fields.into_iter().collect()))
}

pub type Leaves = Vec<(&'static str, Value)>;

struct Thing {
    parent: Option<ThingId>,
    each: Option<u32>,
    leaves: BTreeMap<&'static str, Value>,
}

/// Things with fixed leaves; everything else reads its schema default.
/// Thing `i` has id `i + 1`.
#[derive(Default)]
pub struct Fixed {
    things: Vec<Thing>,
    defaults: RefCell<BTreeMap<String, Value>>,
    /// Leaf reads so far.
    pub reads: usize,
}

impl Fixed {
    pub fn add(&mut self, parent: Option<ThingId>, leaves: &[(&'static str, Value)]) -> ThingId {
        self.add_copy(parent, None, leaves)
    }

    /// A copy made by `structure.each` number `each`.
    pub fn add_copy(
        &mut self,
        parent: Option<ThingId>,
        each: Option<u32>,
        leaves: &[(&'static str, Value)],
    ) -> ThingId {
        self.things.push(Thing { parent, each, leaves: leaves.iter().cloned().collect() });
        self.things.len() as ThingId
    }

    pub fn set(&mut self, thing: ThingId, path: &'static str, value: Value) {
        if let Some(t) = self.things.get_mut(thing as usize - 1) {
            t.leaves.insert(path, value);
        }
    }

    pub fn len(&self) -> usize {
        self.things.len()
    }

    fn default_of(&self, path: &str) -> Value {
        if let Some(value) = self.defaults.borrow().get(path) {
            return value.clone();
        }
        let default = desen_core::schema::entry(path).map_or("none", |e| e.default);
        let value = desen_core::syntax::parse_expr(default).unwrap_or(Value::None);
        self.defaults.borrow_mut().insert(path.to_string(), value.clone());
        value
    }
}

impl Scene for Fixed {
    fn things(&mut self, out: &mut Vec<SceneThing>) {
        out.clear();
        out.extend(self.things.iter().enumerate().map(|(i, t)| SceneThing {
            id: i as ThingId + 1,
            parent: t.parent,
            each: t.each,
        }));
    }

    fn leaf(&mut self, _geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> Value {
        self.reads += 1;
        let path = leaf.path();
        let found = self.things.get(thing as usize - 1).and_then(|t| t.leaves.get(path)).cloned();
        found.unwrap_or_else(|| self.default_of(path))
    }

    fn set_readout(&mut self, _geometry: &Geometry<'_>, _thing: ThingId, _path: &str, _value: Value) -> bool {
        false
    }

    fn layout_changed(&mut self, _geometry: &Geometry<'_>) -> bool {
        false
    }
}

/// A scene the test keeps a handle to while the engine owns it.
#[derive(Clone, Default)]
pub struct Shared(pub Rc<RefCell<Fixed>>);

impl Scene for Shared {
    fn things(&mut self, out: &mut Vec<SceneThing>) {
        self.0.borrow_mut().things(out);
    }

    fn leaf(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> Value {
        self.0.borrow_mut().leaf(geometry, thing, leaf)
    }

    fn set_readout(&mut self, geometry: &Geometry<'_>, thing: ThingId, path: &str, value: Value) -> bool {
        self.0.borrow_mut().set_readout(geometry, thing, path, value)
    }

    fn layout_changed(&mut self, geometry: &Geometry<'_>) -> bool {
        self.0.borrow_mut().layout_changed(geometry)
    }
}

pub fn padding(all: f64) -> Leaves {
    vec![
        ("layout.distribution.padding.top", n(all)),
        ("layout.distribution.padding.end", n(all)),
        ("layout.distribution.padding.bottom", n(all)),
        ("layout.distribution.padding.start", n(all)),
    ]
}

pub fn padding2(horizontal: f64, vertical: f64) -> Leaves {
    vec![
        ("layout.distribution.padding.top", n(vertical)),
        ("layout.distribution.padding.end", n(horizontal)),
        ("layout.distribution.padding.bottom", n(vertical)),
        ("layout.distribution.padding.start", n(horizontal)),
    ]
}

pub fn border(width: f64, rgb: u32) -> Leaves {
    vec![
        ("appearance.border.width.top", n(width)),
        ("appearance.border.width.end", n(width)),
        ("appearance.border.width.bottom", n(width)),
        ("appearance.border.width.start", n(width)),
        ("appearance.border.color", hex(rgb)),
    ]
}

pub fn radius(r: f64) -> Leaves {
    vec![
        ("appearance.border.radius.top-start", n(r)),
        ("appearance.border.radius.top-end", n(r)),
        ("appearance.border.radius.bottom-end", n(r)),
        ("appearance.border.radius.bottom-start", n(r)),
    ]
}

pub fn with(base: &[(&'static str, Value)], more: &[Leaves]) -> Leaves {
    let mut all = base.to_vec();
    for extra in more {
        all.extend_from_slice(extra);
    }
    all
}

/// Named things of the playground scene.
pub struct Playground {
    pub scene: Fixed,
    pub canvas: ThingId,
    pub panel: ThingId,
    pub first_field: Option<ThingId>,
}

fn title(label: &str) -> Leaves {
    with(
        &[
            ("content.text.value", text(label)),
            ("content.text.weight", n(600.0)),
            ("content.text.size", n(11.0)),
            ("content.text.fill", hex(0x6B6B6B)),
        ],
        &[padding2(8.0, 4.0)],
    )
}

/// The playground's panels as fixed values (screens/playground.dsn), with
/// `rows` property rows under the virtualizing Properties panel, as when a
/// thing is selected.
pub fn playground(rows: usize) -> Playground {
    let mut s = Fixed::default();
    let root = s.add(
        None,
        &[
            ("geometry.size.width", sym("fill")),
            ("geometry.size.height", sym("fill")),
            ("layout.flow", sym("horizontal")),
            ("appearance.fill.color", hex(0xFFFFFF)),
        ],
    );
    let sidebar = s.add(
        Some(root),
        &[
            ("geometry.size.width", n(240.0)),
            ("geometry.size.height", sym("fill")),
            ("appearance.fill.color", hex(0xF7F7F7)),
            ("appearance.border.width.end", n(1.0)),
            ("appearance.border.color", hex(0xE3E3E3)),
        ],
    );
    let pages = s.add(Some(sidebar), &with(&[("layout.distribution.gap", n(2.0))], &[padding(8.0)]));
    s.add(Some(pages), &title("Pages"));
    s.add_copy(
        Some(pages),
        Some(1),
        &with(
            &[
                ("appearance.fill.color", hex(0xDCEEFF)),
                ("content.text.value", text("Page 1")),
                ("content.text.weight", n(600.0)),
                ("content.text.size", n(12.0)),
                ("content.text.fill", hex(0x1E1E1E)),
                ("interaction.cursor", sym("pointer")),
            ],
            &[padding2(8.0, 4.0), radius(4.0)],
        ),
    );
    s.add(
        Some(pages),
        &with(
            &[
                ("content.text.value", text("+ Page")),
                ("content.text.size", n(12.0)),
                ("content.text.fill", hex(0x1E1E1E)),
                ("interaction.cursor", sym("pointer")),
            ],
            &[padding2(8.0, 4.0), radius(4.0)],
        ),
    );
    let stage = s.add(
        Some(root),
        &[
            ("geometry.size.width", sym("fill")),
            ("geometry.size.height", sym("fill")),
            ("layout.flow", sym("overlay")),
            ("appearance.clipping", Value::Boolean(true)),
        ],
    );
    let canvas = s.add(
        Some(stage),
        &[
            ("geometry.size.width", sym("fill")),
            ("geometry.size.height", sym("fill")),
            ("layout.flow", sym("free")),
            ("appearance.fill.color", hex(0xEDEDED)),
            ("interaction.cursor", sym("crosshair")),
            ("scroll.scrollable", Value::Boolean(true)),
            ("scroll.axis", sym("both")),
            ("scroll.zoom.min", n(0.1)),
            ("scroll.zoom.max", n(8.0)),
            ("scroll.pan.bounds", sym("unbounded")),
        ],
    );
    let board = s.add(
        Some(canvas),
        &[("layout.flow", sym("free")), ("interaction.pointer.passthrough", Value::Boolean(true))],
    );
    s.add_copy(
        Some(board),
        Some(2),
        &with(
            &[
                ("geometry.position.x", n(120.0)),
                ("geometry.position.y", n(90.0)),
                ("geometry.size.width", n(160.0)),
                ("geometry.size.height", n(100.0)),
                ("appearance.fill.color", hex(0x0D99FF)),
                ("content.text.value", text("Hello")),
                ("content.text.size", n(24.0)),
                ("content.text.fill", hex(0xFFFFFF)),
                ("interaction.pointer.passthrough", Value::Boolean(true)),
            ],
            &[padding(12.0), radius(12.0)],
        ),
    );
    let toolbar = s.add(
        Some(stage),
        &with(
            &[
                ("geometry.position.y", n(-16.0)),
                ("geometry.position.alignment", sym("bottom")),
                ("layout.flow", sym("horizontal")),
                ("layout.distribution.gap", n(4.0)),
                ("appearance.fill.color", hex(0xFFFFFF)),
            ],
            &[padding(4.0), border(1.0, 0xD9D9D9), radius(8.0)],
        ),
    );
    for (label, active) in [("Add", false), ("Select", true)] {
        s.add_copy(
            Some(toolbar),
            Some(3),
            &with(
                &[
                    ("geometry.size.height", n(32.0)),
                    ("appearance.fill.color", if active { hex(0x0D99FF) } else { Value::None }),
                    ("content.text.value", text(label)),
                    ("content.text.size", n(13.0)),
                    ("content.text.vertical-alignment", sym("center")),
                    ("content.text.fill", if active { hex(0xFFFFFF) } else { hex(0x1E1E1E) }),
                    ("interaction.cursor", sym("pointer")),
                ],
                &[padding2(12.0, 0.0), radius(6.0)],
            ),
        );
    }
    let panel = s.add(
        Some(root),
        &with(
            &[
                ("geometry.size.width", n(320.0)),
                ("geometry.size.height", sym("fill")),
                ("layout.distribution.gap", n(4.0)),
                ("appearance.fill.color", hex(0xF7F7F7)),
                ("appearance.border.width.start", n(1.0)),
                ("appearance.border.color", hex(0xE3E3E3)),
                ("scroll.scrollable", Value::Boolean(true)),
                ("scroll.virtualization", Value::Boolean(true)),
            ],
            &[padding(8.0)],
        ),
    );
    s.add(Some(panel), &with(&title("Properties"), &[vec![("layout.distribution.padding.start", n(0.0))]]));
    let paths = desen_core::schema::entries().iter().filter(|e| e.class == desen_core::schema::Class::Leaf);
    let mut first_field = None;
    for (index, entry) in paths.take(rows).enumerate() {
        let row = s.add_copy(
            Some(panel),
            Some(4),
            &[
                ("layout.distribution.gap", n(2.0)),
                ("layout.distribution.padding.top", n(4.0)),
                ("layout.distribution.padding.bottom", n(4.0)),
            ],
        );
        s.add(
            Some(row),
            &[
                ("content.text.value", text(entry.path)),
                ("content.text.size", n(11.0)),
                ("content.text.fill", hex(0x6B6B6B)),
            ],
        );
        let value = if index == 0 { text("#0D99FF") } else { text("") };
        let field = s.add(
            Some(row),
            &with(
                &[
                    ("appearance.fill.color", hex(0xFFFFFF)),
                    ("content.text.font", sym("mono")),
                    ("content.text.size", n(12.0)),
                    ("content.text.fill", hex(0x1E1E1E)),
                    ("input.value", value),
                    ("input.type", sym("line")),
                ],
                &[padding2(6.0, 4.0), border(1.0, 0xD0D0D0), radius(4.0)],
            ),
        );
        first_field.get_or_insert(field);
    }
    Playground { scene: s, canvas, panel, first_field }
}
