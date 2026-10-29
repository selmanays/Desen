//! Read-only semantic observations for the engine's test oracle.
//!
//! This observes existing source cells. It never pulls derived nodes or
//! clones a runtime reference; even a temporary handle clone can enqueue
//! release work when it is dropped.

use super::{Runtime, world};
use super::{SourceIdentity, SourcePayload, SourceSnapshot, SourceSnapshotError};
use crate::eval::node_map::{FieldMap, FieldValue};
use crate::value::{FileRef, SourceRef, Value};
use std::cell::RefCell;

#[derive(Debug, PartialEq, Eq)]
pub enum OracleValue {
    None,
    Boolean(bool),
    Number(u64),
    Length(u64, u64),
    Flex(u64),
    Duration(u64),
    Angle(u64),
    Color([u8; 4]),
    Text(String),
    Symbol(String),
    Asset {
        kind: crate::value::AssetKind,
        bound: bool,
        package: Option<String>,
        stem: String,
        reference: Option<String>,
    },
    Image {
        encoded: Vec<u8>,
        width: u32,
        height: u32,
    },
    Path(String),
    List(Vec<OracleValue>),
    Record(Vec<(String, OracleValue)>),
    Thing {
        identity: Option<String>,
        index: u32,
        generation: u32,
    },
    Time(u64),
    Handle {
        id: u64,
        result_type: String,
    },
    Source(OracleSourceRef),
    File {
        alias: usize,
        name: String,
        mime_type: String,
        size: u64,
        bytes: Option<Vec<u8>>,
        shell_reference: Option<u64>,
    },
    Expr(Box<OracleValue>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OracleSourceIdentity {
    pub thing: String,
    pub layer: world::LayerKind,
    pub declaration: String,
    pub mount_sequence: u64,
}

impl From<SourceIdentity<'_>> for OracleSourceIdentity {
    fn from(identity: SourceIdentity<'_>) -> Self {
        Self {
            thing: identity.thing.to_string(),
            layer: identity.layer,
            declaration: identity.declaration.to_string(),
            mount_sequence: identity.mount_sequence,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum OracleSourceRef {
    Live(OracleSourceIdentity),
    // Invalid references have no authoritative current declaration. Alias
    // ordinals use actual equality in deterministic observation order,
    // never allocation addresses, guessed identities or raw graph indices.
    Retired { alias: usize, result_type: String },
    Foreign { alias: usize, result_type: String },
}

#[derive(Debug, PartialEq, Eq)]
pub enum OracleSourcePayload {
    Stored(OracleValue),
    Deferred,
}

#[derive(Debug, PartialEq, Eq)]
pub struct OracleSource {
    pub identity: OracleSourceIdentity,
    pub result_type: String,
    pub payload: OracleSourcePayload,
}

struct Observer<'a> {
    runtime: &'a Runtime,
    invalid_sources: RefCell<Vec<&'a SourceRef>>,
    files: RefCell<Vec<&'a FileRef>>,
}

impl<'a> Observer<'a> {
    fn new(runtime: &'a Runtime) -> Self {
        Self { runtime, invalid_sources: RefCell::new(Vec::new()), files: RefCell::new(Vec::new()) }
    }

    fn invalid_alias(&self, source: &'a SourceRef) -> usize {
        let mut sources = self.invalid_sources.borrow_mut();
        if let Some(index) = sources.iter().position(|actual| *actual == source) {
            index
        } else {
            let index = sources.len();
            sources.push(source);
            index
        }
    }

    fn reference(&self, source: &'a SourceRef) -> OracleSourceRef {
        match self.runtime.source_snapshot(source) {
            Ok(snapshot) => OracleSourceRef::Live(snapshot.identity.into()),
            Err(SourceSnapshotError::Foreign) => OracleSourceRef::Foreign {
                alias: self.invalid_alias(source),
                result_type: source.result_type().to_string(),
            },
            Err(SourceSnapshotError::Retired) => OracleSourceRef::Retired {
                alias: self.invalid_alias(source),
                result_type: source.result_type().to_string(),
            },
            Err(error) => panic!("a registered source has no authoritative immutable state: {error:?}"),
        }
    }

    fn snapshot(&self, snapshot: SourceSnapshot<'a>) -> OracleSource {
        OracleSource {
            identity: snapshot.identity.into(),
            result_type: snapshot.result_type.to_string(),
            payload: match snapshot.payload {
                SourcePayload::Stored(fields) => OracleSourcePayload::Stored(OracleValue::Record(
                    fields.iter().map(|(key, value)| (key.to_string(), self.value(value))).collect(),
                )),
                SourcePayload::Deferred => OracleSourcePayload::Deferred,
            },
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct OracleThing {
    pub identity: String,
    pub parent: Option<String>,
    pub mount_seq: u64,
    pub locals: Vec<(world::LayerKind, usize, OracleValue)>,
    pub owned_parameters: Vec<(world::LayerKind, usize, OracleValue)>,
    pub key: OracleValue,
    pub item: Option<OracleValue>,
    pub index: Option<OracleValue>,
    pub watchers: Vec<OracleWatcher>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct OracleWatcher {
    pub layer: world::LayerKind,
    pub line: usize,
    pub changes: bool,
    pub holds: bool,
    pub baseline: OracleValue,
    pub fresh: bool,
    pub pending: bool,
    pub previous: OracleValue,
}

#[derive(Debug, PartialEq, Eq)]
pub struct OracleClock {
    pub key: u64,
    pub step: u64,
    pub due: u64,
    pub order: u64,
    pub value: OracleValue,
}

/// A read-only semantic subtotal, not a complete runtime savepoint.
/// File identities are equality aliases, and expressions borrow the same
/// canonical native field representation used by get/put and persistence.
#[derive(Debug, PartialEq)]
pub struct OracleObservation {
    pub things: Vec<OracleThing>,
    pub sources: Vec<OracleSource>,
    pub clocks: Vec<OracleClock>,
    pub rng_state: u64,
    pub mount_seq: u64,
    pub task_seq: u64,
    pub clock_seq: u64,
    pub last_time: u64,
    pub rename_seq: u64,
    pub store: Vec<([u8; 32], Vec<u8>)>,
    pub diagnostics: Vec<crate::diag::Diagnostic>,
    pub reported: Vec<(&'static str, String)>,
}

impl Runtime {
    #[cfg(test)]
    pub(crate) fn oracle_evict_caches(&mut self) {
        self.g.oracle_evict_derived();
    }

    #[cfg(test)]
    pub(crate) fn oracle_observation(&self) -> OracleObservation {
        let observer = Observer::new(self);
        let value = |value| observer.value(value);
        let cell = |node| value(self.g.stored_cell(node).expect("a live semantic source cell"));
        let mut things = Vec::new();
        let mut sources = Vec::new();
        for reference in self.w.pre_order() {
            let thing = self.w.thing(reference).expect("a mounted oracle thing");
            let mut locals = Vec::new();
            let mut owned_parameters = Vec::new();
            for (layer, nodes) in
                [(world::LayerKind::Own, &thing.own), (world::LayerKind::Template, &thing.template_decls)]
            {
                for &node in &nodes.sources {
                    let source = self
                        .w
                        .requests
                        .sources
                        .borrowed_reference(node)
                        .expect("a mounted declaration's real source capability");
                    let snapshot =
                        self.source_snapshot(source).expect("a mounted declaration's immutable source state");
                    sources.push(observer.snapshot(snapshot));
                }
                for (index, &node) in nodes.locals.iter().enumerate() {
                    locals.push((layer, index, cell(node)));
                }
                for (index, &node) in nodes.params.iter().enumerate() {
                    if self.w.live.cells.contains_key(&node) {
                        owned_parameters.push((layer, index, cell(node)));
                    }
                }
            }
            let copy = self.w.copy(thing.copy).expect("the mounted thing's copy");
            let watchers = thing
                .watchers
                .iter()
                .map(|&id| {
                    let watcher = self.w.watcher(id).expect("the thing's live watcher");
                    OracleWatcher {
                        layer: watcher.layer,
                        line: watcher.line,
                        changes: watcher.changes,
                        holds: watcher.holds,
                        baseline: value(&watcher.baseline),
                        fresh: watcher.fresh,
                        pending: watcher.pending,
                        previous: value(&watcher.previous),
                    }
                })
                .collect();
            things.push(OracleThing {
                identity: thing.identity.to_string(),
                parent: thing
                    .parent
                    .map(|parent| self.w.thing(parent).expect("the mounted parent").identity.to_string()),
                mount_seq: thing.mount_seq,
                locals,
                owned_parameters,
                key: value(&copy.key),
                item: copy.item.map(cell),
                index: copy.index.map(cell),
                watchers,
            });
        }
        OracleObservation {
            things,
            sources,
            clocks: self
                .w
                .clocks
                .iter()
                .map(|(&key, timer)| OracleClock {
                    key,
                    step: timer.step.to_bits(),
                    due: timer.due.to_bits(),
                    order: timer.order,
                    value: cell(timer.cell),
                })
                .collect(),
            rng_state: self.w.rng.state(),
            mount_seq: self.w.mount_seq,
            task_seq: self.w.task_seq,
            clock_seq: self.w.clock_seq,
            last_time: self.w.last_time.to_bits(),
            rename_seq: self.w.rename_seq,
            store: self.w.store.iter().map(|(&key, blob)| (key, blob.clone())).collect(),
            diagnostics: self.w.diagnostics.clone(),
            reported: self.w.reported.iter().map(|&(code, ref id)| (code, id.to_string())).collect(),
        }
    }
}

impl<'a> Observer<'a> {
    fn field(&self, field: FieldValue<'a>) -> OracleValue {
        match field {
            FieldValue::Native(value) => self.value(value),
            FieldValue::Text(text) => OracleValue::Text(text.to_string()),
            FieldValue::StaticText(text) => OracleValue::Text(text.to_string()),
            FieldValue::Symbol(symbol) => OracleValue::Symbol(symbol.to_string()),
            FieldValue::Boolean(value) => OracleValue::Boolean(value),
            FieldValue::None => OracleValue::None,
            FieldValue::Hole => OracleValue::Expr(Box::new(OracleValue::Record(vec![(
                "op".into(),
                OracleValue::Text("hole".into()),
            )]))),
            FieldValue::List(list) => {
                OracleValue::List((0..list.entry_count()).map(|index| self.field(list.at(index))).collect())
            }
            FieldValue::Map(map) => {
                let mut fields = Vec::with_capacity(map.entry_count());
                let result: Result<(), std::convert::Infallible> = map.visit(&mut |name, field| {
                    fields.push((name.to_owned(), self.field(field)));
                    Ok(())
                });
                match result {
                    Ok(()) => OracleValue::Record(fields),
                    Err(never) => match never {},
                }
            }
        }
    }
    fn value(&self, value: &'a Value) -> OracleValue {
        match value {
            Value::None => OracleValue::None,
            Value::Boolean(value) => OracleValue::Boolean(*value),
            Value::Number(value) => OracleValue::Number(value.to_bits()),
            Value::Length { px, pct } => OracleValue::Length(px.to_bits(), pct.to_bits()),
            Value::Flex(value) => OracleValue::Flex(value.to_bits()),
            Value::Duration(value) => OracleValue::Duration(value.to_bits()),
            Value::Angle(value) => OracleValue::Angle(value.to_bits()),
            Value::Color(value) => OracleValue::Color([value.r, value.g, value.b, value.a]),
            Value::Text(value) => OracleValue::Text(value.to_string()),
            Value::Symbol(value) => OracleValue::Symbol(value.to_string()),
            Value::Path(value) => OracleValue::Path(value.to_string()),
            Value::List(values) => OracleValue::List(values.iter().map(|v| self.value(v)).collect()),
            Value::Record(values) => OracleValue::Record(
                values.iter().map(|(key, value)| (key.to_string(), self.value(value))).collect(),
            ),
            Value::Thing(reference) => OracleValue::Thing {
                identity: self.runtime.w.thing(*reference).map(|thing| thing.identity.to_string()),
                index: reference.index,
                generation: reference.generation,
            },
            Value::Time(value) => OracleValue::Time(value.to_bits()),
            Value::Handle(handle) => {
                OracleValue::Handle { id: handle.id(), result_type: handle.result_type().to_string() }
            }
            Value::Expr(node) => {
                OracleValue::Expr(Box::new(self.field(FieldValue::Map(FieldMap::Node(node)))))
            }
            Value::File(file) => {
                let mut files = self.files.borrow_mut();
                let alias = match files.iter().position(|seen| FileRef::ptr_eq(seen, file)) {
                    Some(alias) => alias,
                    None => {
                        let alias = files.len();
                        files.push(file);
                        alias
                    }
                };
                OracleValue::File {
                    alias,
                    name: file.name().to_owned(),
                    mime_type: file.mime_type().to_owned(),
                    size: file.size(),
                    bytes: file.bytes().map(<[u8]>::to_vec),
                    shell_reference: file.shell_reference(),
                }
            }
            Value::Image(image) => OracleValue::Image {
                encoded: image.encoded().to_vec(),
                width: image.width(),
                height: image.height(),
            },
            Value::Source(source) => OracleValue::Source(self.reference(source)),
            Value::Asset(asset) => OracleValue::Asset {
                kind: asset.kind(),
                bound: asset.is_bound(),
                package: asset.package().map(str::to_string),
                stem: asset.stem().to_string(),
                reference: (!asset.is_bound() && asset.package().is_none())
                    .then(|| asset.reference().to_string()),
            },
        }
    }
}

#[cfg(test)]
mod source_observer_tests {
    use super::*;
    use crate::runtime::tests::{Harness, package};
    use crate::runtime::{Host, LaunchOptions, NoHost, Runtime, TaskResult};
    use crate::value::{SourceRef, ThingRef};
    use desen_frame::{Request, Response, ResponsePart};
    use std::panic::{AssertUnwindSafe, catch_unwind};

    const HOME: &str = "screens/home.dsn#home";
    const DATA: &str = "screens/home.dsn#home/holder";
    const VIEW: &str = "screens/home.dsn#home/holder/view";

    fn fixture(extra_cells: usize) -> Harness {
        let package = package(
            "home",
            &[
                (
                    "screens/home.dsn",
                    "thing home\n  state.local: { $show: boolean = true }\n  interaction.pointer.click: set $show = not $show\n\n  thing holder\n    existence.mounted: $show\n    data.binding: { $left = items(), $right = items() }\n\n    thing view\n      structure.instance: reader\n      first: $left\n      second: $left\n      third: $right\n",
                ),
                (
                    "templates/reader.dsn",
                    "thing reader\n  structure.template: true\n  structure.parameters: { $first: source<list<number>>, $second: source<list<number>>, $third: source<list<number>> }\n  content.text.value: \"{$first.status}:{$second.status}:{$third.status}\"\n",
                ),
                ("contract.dsn", "data items(): list<number>\n"),
            ],
        );
        let mut rt = Runtime::new(&package).unwrap();
        rt.set_bindings(&package, Some(br#"{"desen":1,"package":"test/app","api":"https://api.example.test","data":{"items":{"get":"/items"}}}"#));
        // Shift only arena allocation, never authored state/mount identities.
        for _ in 0..extra_cells {
            rt.g.cell(Value::None);
        }
        let mut host: Box<dyn Host> = Box::new(NoHost);
        let launched = rt.launch(&mut *host, LaunchOptions::headless(7, 1_000.0));
        Harness { rt, host, time: 1_000.0, launched }
    }

    fn source(h: &mut Harness, thing: ThingRef, name: &str) -> SourceRef {
        let Value::Source(source) = h.state(thing, name) else { panic!("real source capability") };
        source
    }

    fn observe(runtime: &Runtime, value: &Value) -> OracleValue {
        // The compatible legacy oracle explicitly refuses Source. Capture
        // that known refusal and require the actual observer to support it;
        // a parser/fixture/compile failure cannot reach this assertion.
        let result = catch_unwind(AssertUnwindSafe(|| Observer::new(runtime).value(value)));
        assert!(result.is_ok(), "the real source capability must be observable without a pull");
        result.unwrap()
    }

    fn ids(task: &TaskResult) -> Vec<u64> {
        task.effects
            .iter()
            .filter_map(|effect| match effect {
                crate::runtime::Effect::Request(Request::Http(request)) => Some(request.id),
                _ => None,
            })
            .collect()
    }

    fn complete(h: &mut Harness, id: u64, bytes: &[u8]) {
        for part in [
            ResponsePart::Head { status: 200, headers: Vec::new() },
            ResponsePart::Chunk { bytes: bytes.to_vec() },
            ResponsePart::End,
        ] {
            h.time += 1.0;
            h.rt.response_task(&mut *h.host, h.time, &Response { request: id, part });
        }
    }

    #[test]
    fn source_observer_borrows_live_payload_and_normalizes_graph_slots() {
        let mut observations = Vec::new();
        let mut nodes = Vec::new();
        for extra_cells in [0, 11, 37] {
            let mut h = fixture(extra_cells);
            let data = h.find(DATA);
            let view = h.find(VIEW);
            let left = source(&mut h, data, "left");
            let alias = source(&mut h, view, "first");
            let right = source(&mut h, data, "right");
            assert_eq!(left, alias, "the actual readonly parameter retains its source owner");
            assert_ne!(left, right, "equal arguments still declare two actual sources");
            let values =
                Value::list(vec![Value::Source(left.clone()), Value::Source(alias), Value::Source(right)]);
            let clock = h.rt.g.clock();
            let count = h.rt.g.len();
            let before = h.rt.oracle_observation();
            let observed = observe(&h.rt, &values);
            let snapshot = h.rt.source_snapshot(&left).unwrap();
            let Some(Value::Record(actual)) = h.rt.g.stored_cell(left.node()) else {
                panic!("actual native source cell")
            };
            let SourcePayload::Stored(borrowed) = snapshot.payload else {
                panic!("running sources have state cells")
            };
            assert!(std::ptr::eq(borrowed, &**actual), "inspection must borrow the real record");
            assert_eq!(snapshot.identity.thing, DATA);
            assert_eq!(snapshot.identity.declaration, "left");
            assert_eq!(snapshot.identity.layer, world::LayerKind::Own);
            let OracleValue::List(values) = &observed else { panic!("observed list") };
            assert_eq!(values[0], values[1], "aliases normalize to the same declaration lifetime");
            assert_ne!(values[0], values[2], "distinct declarations cannot collapse by equal payload");
            assert_eq!(h.rt.oracle_observation(), before, "inspection changed semantic state");
            assert_eq!(h.rt.g.clock(), clock, "inspection wrote the graph");
            assert_eq!(h.rt.g.len(), count, "inspection materialized a node");
            nodes.push(left.node());
            observations.push(observed);
        }
        assert_ne!(nodes[0], nodes[1], "the fixture must exercise different graph indices");
        assert_ne!(nodes[1], nodes[2]);
        assert_eq!(observations[0], observations[1], "raw graph allocation is not semantic identity");
        assert_eq!(observations[0], observations[2]);
    }

    #[test]
    fn source_observer_preserves_aliases_and_foreign_retired_boundaries() {
        let mut h = fixture(0);
        let mut foreign = fixture(0);
        let data = h.find(DATA);
        let other_data = foreign.find(DATA);
        let retired = source(&mut h, data, "left");
        let first = source(&mut foreign, other_data, "left");
        let second = source(&mut foreign, other_data, "right");
        assert_eq!(retired.node(), first.node(), "different registries really reuse the same node address");
        assert_eq!(h.rt.source_snapshot(&first), Err(SourceSnapshotError::Foreign));
        let original: OracleSourceIdentity = h.rt.source_snapshot(&retired).unwrap().identity.into();
        let home = h.find(HOME);
        h.click(home);
        assert_eq!(h.rt.source_snapshot(&retired), Err(SourceSnapshotError::Retired));
        h.click(home);
        let fresh_data = h.find(DATA);
        let fresh = source(&mut h, fresh_data, "left");
        let remounted: OracleSourceIdentity = h.rt.source_snapshot(&fresh).unwrap().identity.into();
        assert_eq!(original.thing, remounted.thing);
        assert_eq!(original.declaration, remounted.declaration);
        assert_ne!(original.mount_sequence, remounted.mount_sequence, "remount is a new lifetime");
        assert_ne!(retired, fresh, "retired generation cannot retarget a remounted declaration");
        let values = Value::list(vec![
            Value::Source(retired.clone()),
            Value::Source(retired),
            Value::Source(first.clone()),
            Value::Source(second),
            Value::Source(first),
            Value::Source(fresh),
        ]);
        let clock = h.rt.g.clock();
        let count = h.rt.g.len();
        let before = h.rt.oracle_observation();
        let OracleValue::List(values) = observe(&h.rt, &values) else { panic!("observed list") };
        assert!(matches!(&values[0], OracleValue::Source(OracleSourceRef::Retired { alias: 0, .. })));
        assert_eq!(values[0], values[1]);
        assert!(matches!(&values[2], OracleValue::Source(OracleSourceRef::Foreign { alias: 1, .. })));
        assert_eq!(values[2], values[4]);
        assert_ne!(values[2], values[3], "two foreign sources remain distinct actual aliases");
        assert!(
            matches!(&values[5], OracleValue::Source(OracleSourceRef::Live(identity)) if *identity == remounted)
        );
        assert_ne!(values[0], values[2], "retired and foreign are different boundaries");
        assert_eq!(h.rt.oracle_observation(), before);
        assert_eq!(h.rt.g.clock(), clock);
        assert_eq!(h.rt.g.len(), count);
    }

    #[test]
    fn source_observer_tracks_unread_source_records_after_real_responses() {
        let mut h = fixture(0);
        let request_ids = ids(&h.launched);
        assert_eq!(request_ids.len(), 2, "two actual data.binding requests");
        let before = h.rt.oracle_observation();
        assert_eq!(before.sources.len(), 2, "unread source cells are semantic state, not missing cache");
        complete(&mut h, request_ids[0], b"[7,9]");
        let clock = h.rt.g.clock();
        let count = h.rt.g.len();
        let after = h.rt.oracle_observation();
        assert_ne!(before.sources, after.sources, "a real response must change the source observation");
        let left = after.sources.iter().find(|source| source.identity.declaration == "left").unwrap();
        let right = after.sources.iter().find(|source| source.identity.declaration == "right").unwrap();
        let OracleSourcePayload::Stored(OracleValue::Record(fields)) = &left.payload else {
            panic!("actual record")
        };
        assert!(fields.iter().any(|(name, value)| name == "value"
            && *value
                == OracleValue::List(vec![
                    OracleValue::Number(7.0_f64.to_bits()),
                    OracleValue::Number(9.0_f64.to_bits())
                ])));
        assert!(
            fields
                .iter()
                .any(|(name, value)| name == "status" && *value == OracleValue::Symbol("ready".into()))
        );
        assert_eq!(
            before.sources[1], *right,
            "the other declaration must keep its independent loading state"
        );
        assert_eq!(h.rt.oracle_observation(), after);
        assert_eq!(h.rt.g.clock(), clock, "observation cannot evaluate another request");
        assert_eq!(h.rt.g.len(), count);
        // No SourceRef, mutable source_fields or ordinary state read was
        // needed to force the source record into this semantic observation.
        assert!(h.diagnostics().is_empty());
    }
}

#[cfg(test)]
mod file_expr_tests;
