//! Owned deterministic oracle data from borrowed native owners. Neither
//! references nor graph values are cloned, evaluated, retained or released.
use super::{Observer, OracleValue};
use crate::compile::DefId;
use crate::reactive::NodeId;
use crate::runtime::world::{CopyId, LayerKind, Site, SlotId};
use crate::value::{FileRef, List, Record, ThingRef, WeakFileRef};

pub(crate) fn record<const N: usize>(fields: [(&str, OracleValue); N]) -> OracleValue {
    OracleValue::Record(fields.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}
pub(crate) fn text(s: &str) -> OracleValue {
    OracleValue::Text(s.to_string())
}
pub(crate) fn uint(n: u64) -> OracleValue {
    OracleValue::Unsigned(n)
}
pub(crate) fn boolean(b: bool) -> OracleValue {
    OracleValue::Boolean(b)
}
pub(crate) fn real(n: f64) -> OracleValue {
    OracleValue::Number(n.to_bits())
}
pub(crate) fn optional<T>(v: Option<T>, f: impl FnOnce(T) -> OracleValue) -> OracleValue {
    v.map_or(OracleValue::None, f)
}
pub(crate) fn sequence(v: impl IntoIterator<Item = OracleValue>) -> OracleValue {
    OracleValue::List(v.into_iter().collect())
}
pub(crate) fn sorted(v: impl IntoIterator<Item = OracleValue>) -> OracleValue {
    let mut v: Vec<_> = v.into_iter().collect();
    v.sort_by_cached_key(|v| format!("{v:?}"));
    OracleValue::List(v)
}

pub(super) enum FileIdentity<'a> {
    Strong(&'a FileRef),
    Weak(&'a WeakFileRef),
}
impl FileIdentity<'_> {
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Strong(a), Self::Strong(b)) => FileRef::ptr_eq(a, b),
            (Self::Weak(a), Self::Weak(b)) => a.oracle_same(b),
            (Self::Strong(a), Self::Weak(b)) | (Self::Weak(b), Self::Strong(a)) => b.oracle_points_to(a),
        }
    }
}
impl<'a> Observer<'a> {
    pub(in crate::runtime) fn thing_semantic(&self, r: ThingRef) -> OracleValue {
        if let Some(t) = self.runtime.w.thing(r) {
            return record([
                ("kind", text("live-thing")),
                ("identity", text(&t.identity)),
                ("mount", uint(t.mount_seq)),
            ]);
        }
        let mut retired = self.retired_things.borrow_mut();
        let alias = retired.iter().position(|&v| v == r).unwrap_or_else(|| {
            let n = retired.len();
            retired.push(r);
            n
        });
        record([("kind", text("retired-thing")), ("alias", uint(alias as u64))])
    }
    pub(in crate::runtime) fn definition(&self, id: DefId) -> OracleValue {
        if let Some(d) = self.runtime.w.program.def(id)
            && let Some(file) = self.runtime.w.program.file(d.file)
        {
            return record([
                ("file", text(&file.path)),
                ("path", text(&d.path)),
                ("package", optional(file.package.as_deref(), text)),
            ]);
        }
        let mut aliases = self.retired_defs.borrow_mut();
        let alias = aliases.iter().position(|&v| v == id).unwrap_or_else(|| {
            let n = aliases.len();
            aliases.push(id);
            n
        });
        record([("kind", text("retired-definition")), ("alias", uint(alias as u64))])
    }
    pub(in crate::runtime) fn slot(&self, id: SlotId) -> OracleValue {
        if let Some(s) = self.runtime.w.slot(id) {
            return record([
                ("definition", self.definition(s.def)),
                (
                    "roots",
                    sequence(
                        s.copies
                            .iter()
                            .filter_map(|&c| self.runtime.w.copy(c))
                            .filter_map(|c| c.thing)
                            .map(|r| self.thing_semantic(r)),
                    ),
                ),
                ("parent", optional(s.parent, |r| self.thing_semantic(r))),
                (
                    "lexical",
                    optional(s.lexical, |(r, l)| {
                        record([("thing", self.thing_semantic(r)), ("layer", text(layer(l)))])
                    }),
                ),
            ]);
        }
        let mut aliases = self.retired_slots.borrow_mut();
        let alias = aliases.iter().position(|&v| v == id).unwrap_or_else(|| {
            let n = aliases.len();
            aliases.push(id);
            n
        });
        record([("kind", text("retired-slot")), ("alias", uint(alias as u64))])
    }
    pub(in crate::runtime) fn copy(&self, id: CopyId) -> OracleValue {
        if let Some(c) = self.runtime.w.copy(id) {
            return record([
                ("slot", self.slot(c.slot)),
                ("key", self.value(&c.key)),
                ("thing", optional(c.thing, |r| self.thing_semantic(r))),
            ]);
        }
        let mut aliases = self.retired_copies.borrow_mut();
        let alias = aliases.iter().position(|&v| v == id).unwrap_or_else(|| {
            let n = aliases.len();
            aliases.push(id);
            n
        });
        record([("kind", text("retired-copy")), ("alias", uint(alias as u64))])
    }
    pub(in crate::runtime) fn site(&self, site: Site) -> OracleValue {
        match site {
            Site::Thing(r, l) => record([("thing", self.thing_semantic(r)), ("layer", text(layer(l)))]),
            Site::Copy(c, l) => record([("copy", self.copy(c)), ("layer", text(layer(l)))]),
            Site::Definition(d) => record([("definition", self.definition(d))]),
        }
    }
    pub(in crate::runtime) fn list(&self, list: &'a List) -> OracleValue {
        sequence(list.iter().map(|v| self.value(v)))
    }
    pub(in crate::runtime) fn record_value(&self, r: &'a Record) -> OracleValue {
        OracleValue::Record(r.iter().map(|(k, v)| (k.to_string(), self.value(v))).collect())
    }
    pub(in crate::runtime) fn cell_address(&self, id: NodeId) -> OracleValue {
        for r in self.runtime.w.pre_order() {
            let t = self.runtime.w.thing(r).expect("actual mounted thing");
            for (l, nodes, def) in
                [(LayerKind::Own, &t.own, Some(t.def)), (LayerKind::Template, &t.template_decls, t.template)]
            {
                for (kind, cells) in [("local", &nodes.locals), ("source", &nodes.sources)] {
                    if let Some(index) = cells.iter().position(|&n| n == id) {
                        return record([
                            ("thing", self.thing_semantic(r)),
                            ("layer", text(layer(l))),
                            ("kind", text(kind)),
                            ("declaration", uint(index as u64)),
                            ("definition", optional(def, |d| self.definition(d))),
                        ]);
                    }
                }
                if let Some((&index, _)) = nodes.params.iter().find(|(_, node)| **node == id) {
                    return record([
                        ("thing", self.thing_semantic(r)),
                        ("layer", text(layer(l))),
                        ("kind", text("parameter")),
                        ("declaration", uint(index as u64)),
                        ("definition", optional(def, |d| self.definition(d))),
                    ]);
                }
                if nodes.history.as_ref().is_some_and(|h| crate::runtime::history::oracle_signal(h) == id) {
                    return record([
                        ("thing", self.thing_semantic(r)),
                        ("layer", text(layer(l))),
                        ("kind", text("history-signal")),
                    ]);
                }
            }
            for (kind, cells) in [("readout", &t.readouts)] {
                for (name, &cell) in cells {
                    if cell == id {
                        return record([
                            ("thing", self.thing_semantic(r)),
                            ("kind", text(kind)),
                            ("name", text(name)),
                        ]);
                    }
                }
            }
            for (kind, cells) in [("bind", &t.binds), ("moved", &t.moved)] {
                for (leaf, &cell) in cells {
                    if cell == id {
                        return record([
                            ("thing", self.thing_semantic(r)),
                            ("kind", text(kind)),
                            ("leaf", text(leaf.path())),
                        ]);
                    }
                }
            }
            if t.visibility == Some(id) {
                return record([("thing", self.thing_semantic(r)), ("kind", text("visibility"))]);
            }
            let c = self.runtime.w.copy(t.copy).expect("mounted copy");
            for (kind, cell) in [("item", c.item), ("index", c.index)] {
                if cell == Some(id) {
                    return record([("copy", self.copy(t.copy)), ("kind", text(kind))]);
                }
            }
        }
        for (name, &cell) in &self.runtime.w.globals {
            if cell == id {
                return record([("global", text(name))]);
            }
        }
        if self.runtime.w.root_modes == Some(id) {
            return record([("kind", text("root-modes"))]);
        }
        if let Some(handle) = self.runtime.w.requests.oracle_cell_handle(id) {
            return record([("kind", text("request-result")), ("handle", uint(handle))]);
        }
        if let Some(kind) = self.runtime.w.nodes.get(&id) {
            use crate::runtime::world::NodeKind;
            match *kind {
                NodeKind::Derived { thing, layer: l, index } => {
                    return record([
                        ("kind", text("derived")),
                        ("thing", self.thing_semantic(thing)),
                        ("layer", text(layer(l))),
                        ("declaration", uint(index as u64)),
                    ]);
                }
                NodeKind::DataArguments { site, index, .. } => {
                    return record([
                        ("kind", text("source-arguments")),
                        ("site", self.site(site)),
                        ("declaration", uint(index as u64)),
                    ]);
                }
                NodeKind::DataSource { thing, layer: l, index } => {
                    return record([
                        ("kind", text("data-source")),
                        ("thing", self.thing_semantic(thing)),
                        ("layer", text(layer(l))),
                        ("declaration", uint(index as u64)),
                    ]);
                }
                NodeKind::Param { copy, index } => {
                    return record([
                        ("kind", text("copy-parameter")),
                        ("copy", self.copy(copy)),
                        ("parameter", uint(index as u64)),
                    ]);
                }
                NodeKind::BindAliases { copy } => {
                    return record([("kind", text("copy-bind-aliases")), ("copy", self.copy(copy))]);
                }
                NodeKind::Source { slot } => {
                    return record([("kind", text("slot-source")), ("slot", self.slot(slot))]);
                }
                NodeKind::Mounted { copy } => {
                    return record([("kind", text("copy-mounted")), ("copy", self.copy(copy))]);
                }
                _ => {}
            }
        }
        let mut aliases = self.opaque_cells.borrow_mut();
        let alias = aliases.iter().position(|&n| n == id).unwrap_or_else(|| {
            let n = aliases.len();
            aliases.push(id);
            n
        });
        record([("kind", text("opaque-native-cell")), ("alias", uint(alias as u64))])
    }
    pub(in crate::runtime) fn cell(&self, id: NodeId) -> OracleValue {
        record([
            ("address", self.cell_address(id)),
            ("stored", optional(self.runtime.g.stored_cell(id), |v| self.value(v))),
        ])
    }
    pub(super) fn file_alias(&self, id: FileIdentity<'a>) -> usize {
        let mut files = self.files.borrow_mut();
        files.iter().position(|v| v.same(&id)).unwrap_or_else(|| {
            let n = files.len();
            files.push(id);
            n
        })
    }
    pub(in crate::runtime) fn weak_file(&self, file: &'a WeakFileRef) -> OracleValue {
        record([
            ("alias", uint(self.file_alias(FileIdentity::Weak(file)) as u64)),
            ("live", boolean(file.oracle_live())),
        ])
    }
}
pub(crate) fn layer(l: LayerKind) -> &'static str {
    match l {
        LayerKind::Own => "own",
        LayerKind::Template => "template",
    }
}

impl<'a> Observer<'a> {
    pub(in crate::runtime) fn held_sources(&self) -> OracleValue {
        let globals = sequence(
            self.runtime
                .w
                .globals
                .iter()
                .map(|(name, &cell)| record([("name", text(name)), ("cell", self.cell(cell))])),
        );
        let things = sequence(self.runtime.w.pre_order().into_iter().map(|r| {
            let t = self.runtime.w.thing(r).expect("actual held-source owner");
            record([
                ("thing", self.thing_semantic(r)),
                ("readouts", self.native_readouts(t)),
                (
                    "binds",
                    sequence(t.binds.iter().map(|(leaf, &cell)| {
                        record([("leaf", text(leaf.path())), ("cell", self.cell(cell))])
                    })),
                ),
                (
                    "moved",
                    sequence(t.moved.iter().map(|(leaf, &cell)| {
                        record([("leaf", text(leaf.path())), ("cell", self.cell(cell))])
                    })),
                ),
                (
                    "holds",
                    sequence(t.holds.iter().map(|(leaf, (cell, baseline))| {
                        record([
                            ("leaf", text(leaf.path())),
                            ("cell", self.cell(*cell)),
                            ("baseline", self.value(baseline)),
                        ])
                    })),
                ),
                (
                    "visibility",
                    optional(
                        t.visibility.filter(|&cell| {
                            self.runtime.g.stored_cell(cell).is_some_and(|value| !value.is_none())
                        }),
                        |cell| self.cell(cell),
                    ),
                ),
            ])
        }));
        record([
            ("globals", globals),
            ("root_modes", optional(self.runtime.w.root_modes, |n| self.cell(n))),
            ("things", things),
            (
                "canvas_forced",
                optional(self.runtime.w.canvas.as_ref(), |canvas| self.record_value(&canvas.forced)),
            ),
        ])
    }
}

impl<'a> Observer<'a> {
    pub(in crate::runtime) fn page_position(&self, p: &'a crate::binding::PagePosition) -> OracleValue {
        match p {
            crate::binding::PagePosition::Start => text("start"),
            crate::binding::PagePosition::Cursor(v) => {
                record([("kind", text("cursor")), ("value", self.value(v))])
            }
            crate::binding::PagePosition::Offset(n) => {
                record([("kind", text("offset")), ("value", uint(*n))])
            }
            crate::binding::PagePosition::Number(n) => {
                record([("kind", text("number")), ("value", uint(*n))])
            }
        }
    }
    pub(in crate::runtime) fn source(&self, s: &'a crate::value::SourceRef) -> OracleValue {
        OracleValue::Source(self.reference(s))
    }
}

impl<'a> Observer<'a> {
    pub(in crate::runtime) fn handle(&self, h: &'a crate::value::HandleRef) -> OracleValue {
        let reference = match self.runtime.w.requests.oracle_local_handle(h) {
            Some(live) => record([
                ("kind", text(if live { "live-local-handle" } else { "retired-local-handle" })),
                ("id", uint(h.id())),
            ]),
            None => {
                let mut aliases = self.foreign_handles.borrow_mut();
                let alias = aliases.iter().position(|&held| held == h).unwrap_or_else(|| {
                    let n = aliases.len();
                    aliases.push(h);
                    n
                });
                record([("kind", text("foreign-handle")), ("alias", uint(alias as u64))])
            }
        };
        OracleValue::Handle {
            id: h.id(),
            result_type: h.result_type().to_string(),
            reference: Box::new(reference),
        }
    }
}

impl<'a> Observer<'a> {
    pub(in crate::runtime) fn stored(&self, cell: NodeId) -> OracleValue {
        optional(self.runtime.g.stored_cell(cell), |value| self.value(value))
    }
    pub(in crate::runtime) fn reported_things(
        &self,
        reports: Option<&crate::runtime::Reports>,
    ) -> OracleValue {
        sequence(reports.into_iter().flat_map(|reports| {
            let places = reports.0.borrow();
            if places.oracle_cache_only && self.runtime.g.oracle_cache_reports_only() {
                return Vec::new();
            }
            places
                .list
                .iter()
                .map(|&owner| {
                    self.runtime.w.things.get(owner as usize).map_or(OracleValue::None, |entry| {
                        self.thing_semantic(ThingRef { index: owner, generation: entry.generation })
                    })
                })
                .collect::<Vec<_>>()
        }))
    }
    pub(in crate::runtime) fn world_future(&self) -> OracleValue {
        let w = &self.runtime.w;
        record([
            ("presentations", w.presentations.oracle_snapshot(self)),
            ("media", optional(w.media.as_deref(), |m| m.oracle_snapshot(self))),
            ("images", w.images.oracle_snapshot(self)),
            ("accessibility", optional(w.accessibility.as_deref(), |a| a.oracle_snapshot(self))),
            ("drawing_handles", w.drawings.oracle_handles()),
            (
                "moves",
                sequence(w.moves.iter().map(|(thing, leaf)| {
                    record([("thing", self.thing_semantic(*thing)), ("leaf", text(leaf.path()))])
                })),
            ),
            (
                "visibility_events",
                sequence(w.visibility_events.iter().map(|(thing, shown)| {
                    record([("thing", self.thing_semantic(*thing)), ("shown", boolean(*shown))])
                })),
            ),
            (
                "layout_update_events",
                sequence(w.layout_update_events.iter().map(|&thing| self.thing_semantic(thing))),
            ),
            (
                "layout_updated_frame",
                sorted(w.layout_updated_frame.iter().map(|&thing| self.thing_semantic(thing))),
            ),
            ("source_pending_entry", boolean(w.source_pending_entry)),
        ])
    }
}

impl<'a> Observer<'a> {
    fn native_readouts(&self, thing: &'a crate::runtime::world::ThingRec) -> OracleValue {
        sequence(thing.readouts.iter().filter_map(|(name, &cell)| {
            // A read may create a derived cache or a source Cell holding
            // the exact pre-read value. Neither is a state change.
            let value = self.runtime.g.stored_cell(cell)?;
            let forced = self.runtime.w.canvas.as_ref().and_then(|canvas| {
                [thing.identity.as_ref(), "*"].into_iter().find_map(|at| match canvas.forced.get(at) {
                    Some(crate::value::Value::Record(paths)) => paths.get(name),
                    _ => None,
                })
            });
            let initial = if let Some(forced) = forced {
                value == forced
            } else if let Some(entry) = crate::schema::readout(name) {
                // Existing immutable schema literal, without changing the
                // TLS default cache, pulling graph nodes or invoking a VM.
                value == &crate::syntax::parse_expr(entry.default).expect("a verified schema readout default")
            } else {
                value.is_none()
            };
            (!initial).then(|| record([("name", text(name)), ("value", self.value(value))]))
        }))
    }
}
