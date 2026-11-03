//! The runtime behind the engine's [`Program`] boundary: things named by
//! their mount serial, parameterized readouts answered from the laid-out
//! geometry (schema/00 §10), and tasks, dispatch and bind writes passed
//! through.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

use desen_frame::{EnvironmentUpdate, Launch, Modality};

use super::pipeline::{point_value, record};
use super::program::{Effects, Event, Field, Outcome, Payload, PayloadCall, Program, QueuedEvent, TaskKind};
use super::scene::{Geometry, GeometryError, GeometrySnapshot, Reports, Scene, SceneThing, Space, ThingId};
use crate::base::hash::WordMap;
use crate::compile::{CompileError, DefId};
use crate::diag::Diagnostic;
use crate::eval::{EvalError, EvalResult};
use crate::interaction::keys::HistoryCommand;
use crate::layout;
use crate::runtime::{
    self, BindSource, Effect, HistoryInput, Host, LaunchOptions, Parents, Runtime, TaskResult,
};
use crate::schema::Leaf;
use crate::syntax::document::Package;
use crate::value::{ThingRef, Value};

/// Thing references and mount serials of the last listing.
#[derive(Debug, Default)]
struct Names {
    refs: WordMap<ThingId, ThingRef>,
    last_ref: Cell<Option<(ThingId, Option<ThingRef>)>>,
    ids: WordMap<ThingRef, ThingId>,
    covered: BTreeMap<ThingId, Rc<GeometrySnapshot>>,
    #[cfg(test)]
    ref_lookups: Cell<usize>,
}

/// A running package (07) as the engine's program.
pub struct Running {
    runtime: Runtime,
    semantics_allocation: Option<crate::base::memory::Allocation>,
    announcement_sink: Option<Rc<dyn Fn(Vec<desen_frame::Announcement>)>>,
    names: Names,
    closed_focus_scopes: Vec<crate::interaction::focus::ClosedScope<ThingId>>,
    exits: Vec<crate::motion::exit::Change>,
    listed: Vec<SceneThing>,
    listing_mark: Option<u64>,
    #[cfg(test)]
    pub(super) name_builds: usize,
    #[cfg(test)]
    pub(super) listing_builds: usize,
    /// Each `structure.each`'s number, by its copies' parent and definition.
    groups: WordMap<(ThingRef, DefId), u32>,
    /// The number the next `each` gets; numbers are never reused.
    next_group: u32,
    modality: Option<Modality>,
    pagination: Vec<ThingRef>,
}

impl Running {
    /// Lowers a checked package.
    pub fn new(package: &Package) -> Result<Running, CompileError> {
        Ok(Self::from_runtime(Runtime::new(package)?))
    }

    pub(crate) fn with_dependencies(
        package: &Package,
        dependencies: &[(String, Package)],
        context: &crate::check::Context,
        source_hash: crate::base::sha256::Digest,
    ) -> Result<Running, CompileError> {
        Ok(Self::from_runtime(Runtime::with_dependencies(package, dependencies, context, source_hash)?))
    }

    pub fn for_samples(package: &Package, options: runtime::SampleOptions) -> Result<Running, CompileError> {
        Ok(Self::from_runtime(Runtime::for_samples(package, options)?))
    }

    pub(crate) fn from_runtime(runtime: Runtime) -> Running {
        Running {
            runtime,
            semantics_allocation: None,
            announcement_sink: None,
            names: Names::default(),
            closed_focus_scopes: Vec::new(),
            exits: Vec::new(),
            listed: Vec::new(),
            listing_mark: None,
            #[cfg(test)]
            name_builds: 0,
            #[cfg(test)]
            listing_builds: 0,
            groups: WordMap::default(),
            next_group: 0,
            modality: None,
            pagination: Vec::new(),
        }
    }

    pub fn set_images(&mut self, images: crate::runtime::images::Catalog) {
        self.runtime.set_images(images);
    }

    pub fn runtime(&self) -> &Runtime {
        &self.runtime
    }

    /// The retainers that `take_touched` keeps reports for.
    #[cfg(test)]
    pub(super) fn report_count(&self) -> usize {
        self.runtime.report_count()
    }

    pub fn runtime_mut(&mut self) -> &mut Runtime {
        &mut self.runtime
    }

    /// The mount serial of a thing reference, if it was listed.
    pub fn id_of(&self, thing: ThingRef) -> Option<ThingId> {
        self.names.ids.get(&thing).copied()
    }

    /// The thing reference of a listed thing.
    pub fn ref_of(&self, thing: ThingId) -> Option<ThingRef> {
        if let Some((id, reference)) = self.names.last_ref.get()
            && id == thing
        {
            return reference;
        }
        #[cfg(test)]
        self.names.ref_lookups.set(self.names.ref_lookups.get() + 1);
        let reference = self.names.refs.get(&thing).copied();
        self.names.last_ref.set(Some((thing, reference)));
        reference
    }

    #[cfg(test)]
    pub(super) fn take_ref_lookups(&self) -> usize {
        self.names.ref_lookups.replace(0)
    }
}

/// The readouts the runtime asks the engine for while it evaluates.
struct Readouts<'g> {
    geometry: &'g Geometry<'g>,
    names: &'g Names,
}

fn not_laid_out(detail: &str) -> EvalError {
    EvalError::new("R7011", format!("{detail} goes through a thing that is missing or was never laid out."))
}

impl Readouts<'_> {
    fn geometry(&self, thing: Option<ThingId>) -> Geometry<'_> {
        thing
            .and_then(|id| self.names.covered.get(&id))
            .map_or(*self.geometry, |snapshot| snapshot.geometry(self.geometry))
    }
    fn space(&self, value: &Value) -> EvalResult<Space> {
        match value {
            Value::Symbol(name) => match &**name {
                "screen" => Ok(Space::Screen),
                "viewport" => Ok(Space::Viewport),
                "world" => Ok(Space::World),
                "local" => Ok(Space::Local),
                other => Err(EvalError::new("R7005", format!("`{other}` is not a space."))),
            },
            Value::Thing(r) => self
                .names
                .ids
                .get(r)
                .map(|&id| Space::Thing(id))
                .ok_or_else(|| not_laid_out("A space argument")),
            _ => Err(not_laid_out("A space argument")),
        }
    }

    fn error(error: GeometryError) -> EvalError {
        match error {
            GeometryError::NotLaidOut(_) => not_laid_out("A geometry readout"),
            GeometryError::Singular => {
                EvalError::new("R7004", "The transform chain cannot map this value: it is singular.")
            }
        }
    }
}

fn number_of(record: &Value, field: &str) -> Option<f64> {
    match record {
        Value::Record(r) => match r.get(field) {
            Some(Value::Number(x)) => Some(*x),
            _ => None,
        },
        _ => None,
    }
}

fn rect_value(r: layout::Rect) -> Value {
    let n = |x: f64| Value::number(x).unwrap_or(Value::Number(0.0));
    record(&[("x", n(r.x)), ("y", n(r.y)), ("width", n(r.width)), ("height", n(r.height))])
}

impl Readouts<'_> {
    /// A readout of a mounted thing the engine has not listed yet, so never
    /// laid out (schema/00 §10.7): its `bounds` and `content` are a
    /// zero-size rect at the content box origin of its nearest listed
    /// ancestor, or at the viewport origin when it has none; its other
    /// readouts have nothing to report.
    fn unlisted(
        &self,
        thing: ThingRef,
        path: &str,
        args: &[Value],
        parents: &Parents<'_>,
    ) -> Option<EvalResult<Value>> {
        if !matches!(path, "geometry.space.bounds" | "geometry.space.content") {
            return None;
        }
        let mut ancestor = parents.parent(thing);
        while let Some(at) = ancestor
            && !self.names.ids.contains_key(&at)
        {
            ancestor = parents.parent(at);
        }
        let listed = ancestor.and_then(|at| self.names.ids.get(&at).copied());
        let geometry = self.geometry(listed);
        let result = self
            .space(args.first().unwrap_or(&Value::None))
            .and_then(|space| geometry.unlisted(listed, space).map(rect_value).map_err(Readouts::error));
        Some(result)
    }
}

impl Host for Readouts<'_> {
    fn payload_point(
        &mut self,
        thing: ThingRef,
        point: (f64, f64),
        space: &Value,
    ) -> Option<EvalResult<Value>> {
        Some((|| {
            let id =
                self.names.ids.get(&thing).copied().ok_or_else(|| not_laid_out("A payload coordinate"))?;
            let point = self
                .geometry
                .painted_point(id, layout::Point::new(point.0, point.1), Space::Viewport, self.space(space)?)
                .map_err(Readouts::error)?;
            Ok(point_value(point.x, point.y))
        })())
    }

    fn payload_vector(
        &mut self,
        thing: ThingRef,
        vector: (f64, f64),
        space: &Value,
    ) -> Option<EvalResult<Value>> {
        Some((|| {
            let id =
                self.names.ids.get(&thing).copied().ok_or_else(|| not_laid_out("A payload coordinate"))?;
            let space = self.space(space)?;
            let point = self
                .geometry
                .painted_vector(id, layout::Point::new(vector.0, vector.1), Space::Viewport, space)
                .map_err(Readouts::error)?;
            Ok(point_value(point.x, point.y))
        })())
    }

    fn readout_call(
        &mut self,
        thing: ThingRef,
        path: &str,
        args: &[Value],
        parents: &Parents<'_>,
    ) -> Option<EvalResult<Value>> {
        let Some(&id) = self.names.ids.get(&thing) else {
            return self.unlisted(thing, path, args, parents);
        };
        if !self.geometry.contains(id) && !self.names.covered.contains_key(&id) {
            return self.unlisted(thing, path, args, parents);
        }
        let geometry = self.geometry(Some(id));
        match path {
            "geometry.space.bounds" => {
                let result = self
                    .space(args.first().unwrap_or(&Value::None))
                    .and_then(|space| geometry.bounds(id, space).map(rect_value).map_err(Readouts::error));
                Some(result)
            }
            "geometry.space.content" => {
                let result = self
                    .space(args.first().unwrap_or(&Value::None))
                    .and_then(|space| geometry.content(id, space).map(rect_value).map_err(Readouts::error));
                Some(result)
            }
            "interaction.pointer.position" => {
                let result =
                    self.space(args.first().unwrap_or(&Value::None)).and_then(|space| {
                        match geometry.pointer_position(id, space) {
                            None => Ok(Value::None),
                            Some(point) => point.map(|p| point_value(p.x, p.y)).map_err(Readouts::error),
                        }
                    });
                Some(result)
            }
            "interaction.pointer.delta" => {
                let result = self.space(args.first().unwrap_or(&Value::None)).and_then(|space| {
                    geometry.pointer_delta(id, space).map(|p| point_value(p.x, p.y)).map_err(Readouts::error)
                });
                Some(result)
            }
            "input.caret.bounds" => {
                let result =
                    self.space(args.first().unwrap_or(&Value::None)).and_then(|space| {
                        match geometry.caret_bounds(id, space) {
                            None => Ok(Value::None),
                            Some(rect) => rect.map(rect_value).map_err(Readouts::error),
                        }
                    });
                Some(result)
            }
            "geometry.space.convert" => {
                let value = args.first().cloned().unwrap_or(Value::None);
                let from = args.get(1).unwrap_or(&Value::None);
                let to = args.get(2).unwrap_or(&Value::None);
                let result = self.space(from).and_then(|from| {
                    let to = self.space(to)?;
                    match (number_of(&value, "width"), number_of(&value, "height")) {
                        (Some(width), Some(height)) => {
                            let x = number_of(&value, "x").unwrap_or(0.0);
                            let y = number_of(&value, "y").unwrap_or(0.0);
                            let rect = layout::Rect::new(x, y, width, height);
                            geometry.convert_rect(id, rect, from, to).map(rect_value).map_err(Readouts::error)
                        }
                        _ => {
                            let point = layout::Point::new(
                                number_of(&value, "x").unwrap_or(0.0),
                                number_of(&value, "y").unwrap_or(0.0),
                            );
                            geometry
                                .convert_point(id, point, from, to)
                                .map(|p| point_value(p.x, p.y))
                                .map_err(Readouts::error)
                        }
                    }
                });
                Some(result)
            }
            _ => None,
        }
    }
}

fn effects(
    result: TaskResult,
    closed: &mut Vec<crate::interaction::focus::ClosedScope<ThingId>>,
    exits: &mut Vec<crate::motion::exit::Change>,
) -> Effects {
    let mut out = Effects::default();
    for effect in result.effects {
        match effect {
            Effect::Focus(target) => out.focus.push(target),
            Effect::ClosedFocus(scope) => closed.push(scope),
            Effect::Exit(exit) => exits.push(exit),
            Effect::StorageWrite { address, blob } => {
                out.requests.push(desen_frame::Request::StorageWrite { key: address, value: blob });
            }
            Effect::Request(request) => out.requests.push(request),
            Effect::Navigate { .. } | Effect::Overlay { .. } => {}
        }
    }
    out
}

fn task_kind(kind: TaskKind) -> runtime::TaskKind {
    match kind {
        TaskKind::Input { activation } => runtime::TaskKind::Input { activation },
        TaskKind::FollowUp { activation } => runtime::TaskKind::FollowUp { activation },
        TaskKind::Layout => runtime::TaskKind::Layout,
        TaskKind::Environment => runtime::TaskKind::Environment,
    }
}

impl Running {
    fn complete(
        &mut self,
        geometry: &Geometry<'_>,
        previous: Option<ThingRef>,
        mut result: TaskResult,
    ) -> Effects {
        if let Some(sink) = &self.announcement_sink {
            sink(std::mem::take(&mut result.announcements));
        }
        if previous != self.runtime.root() {
            let snapshot = Rc::new(geometry.snapshot());
            for id in geometry.listed() {
                if self.names.refs.get(&id).is_some_and(|&thing| self.runtime.is_mounted(thing)) {
                    self.names.covered.insert(id, snapshot.clone());
                }
            }
            self.names.covered.retain(|id, _| {
                self.names.refs.get(id).is_some_and(|&thing| {
                    self.runtime.is_mounted(thing) && self.runtime.destination_covered(thing)
                })
            });
            self.refresh_names(&self.runtime.listing());
        }
        effects(result, &mut self.closed_focus_scopes, &mut self.exits)
    }

    fn refresh_names(&mut self, things: &[runtime::ListedThing]) {
        let same = things.len() == self.names.refs.len()
            && things.iter().all(|info| self.names.refs.get(&info.mount_seq) == Some(&info.thing));
        if same {
            return;
        }
        #[cfg(test)]
        {
            self.name_builds += 1;
        }
        self.names.last_ref.set(None);
        // Built at once: each map sorts its keys and fills its nodes in order.
        self.names.refs = things.iter().map(|info| (info.mount_seq, info.thing)).collect();
        self.names.ids = things.iter().map(|info| (info.thing, info.mount_seq)).collect();
        self.names.covered.retain(|id, _| self.names.refs.contains_key(id));
    }

    fn event(event: &Event) -> runtime::Event {
        runtime::Event::Ontology { path: event.path, filters: event.filters.clone() }
    }

    fn payload(&self, payload: &Payload) -> runtime::Payload {
        let fields = match &payload.fields {
            None => Value::None,
            Some(fields) => Value::Record(Rc::new(
                fields
                    .iter()
                    .map(|(name, field)| {
                        let value = match field {
                            Field::Value(v) => v.clone(),
                            Field::Thing(t) => {
                                t.and_then(|t| self.ref_of(t)).map_or(Value::None, Value::Thing)
                            }
                        };
                        (name.clone(), value)
                    })
                    .collect(),
            )),
        };
        let calls = payload
            .calls
            .iter()
            .map(|(name, call)| {
                let call = match *call {
                    PayloadCall::Point { x, y } => runtime::PayloadCall::Point { x, y },
                    PayloadCall::Delta { from, to } => runtime::PayloadCall::Delta { from, to },
                };
                (name.clone(), call)
            })
            .collect();
        runtime::Payload { fields, calls }
    }

    /// A payload the runtime holds, as the engine gave it: thing fields
    /// name their things again.
    fn engine_payload(&self, payload: &runtime::Payload) -> Payload {
        let fields = match &payload.fields {
            Value::Record(fields) => Some(
                fields
                    .iter()
                    .map(|(name, value)| {
                        let field = match value {
                            Value::Thing(r) => Field::Thing(self.id_of(*r)),
                            other => Field::Value(other.clone()),
                        };
                        (name.clone(), field)
                    })
                    .collect(),
            ),
            _ => None,
        };
        let calls = payload
            .calls
            .iter()
            .map(|(name, call)| {
                let call = match *call {
                    runtime::PayloadCall::Point { x, y } => PayloadCall::Point { x, y },
                    runtime::PayloadCall::Delta { from, to } => PayloadCall::Delta { from, to },
                };
                (name.clone(), call)
            })
            .collect();
        Payload { fields, calls }
    }
}

fn outcome(outcome: runtime::DispatchOutcome) -> Outcome {
    Outcome { prevented: outcome.prevented, stopped: outcome.stopped, consumed: outcome.consumed }
}

impl Scene for Running {
    fn take_exits(&mut self) -> Vec<crate::motion::exit::Change> {
        std::mem::take(&mut self.exits)
    }
    fn restore_exit(
        &mut self,
        geometry: &Geometry<'_>,
        id: ThingId,
        from: Vec<(Leaf, Value)>,
        exit: &crate::motion::exit::Exit,
    ) {
        if let Some(thing) = self.names.refs.get(&id).copied() {
            let mut host = Readouts { names: &self.names, geometry };
            self.runtime.restore_exit(&mut host, thing, from, exit);
        }
    }
    fn motion_error(&mut self, code: &'static str, message: &str) {
        self.runtime.motion_error(code, message);
    }

    fn thing_id(&self, thing: ThingRef) -> Option<ThingId> {
        self.id_of(thing)
    }

    fn input_root(&self) -> Option<ThingId> {
        self.runtime.root().and_then(|root| self.id_of(root))
    }
    fn overlay_root(&self, thing: ThingId) -> bool {
        self.ref_of(thing).is_some_and(|root| self.runtime.overlay_root(root))
    }

    fn overlay_trap_default(&mut self, geometry: &Geometry<'_>, thing: ThingId) -> Option<bool> {
        let thing = self.ref_of(thing)?;
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.overlay_trap_default(&mut host, thing)
    }

    fn things(&mut self, out: &mut Vec<SceneThing>) {
        out.clear();
        if self.listing_mark.is_some_and(|mark| self.runtime.structure_unchanged_since(mark)) {
            out.extend_from_slice(&self.listed);
            return;
        }
        #[cfg(test)]
        {
            self.listing_builds += 1;
        }
        self.listed.clear();
        self.pagination.clear();
        let things = self.runtime.listing();
        self.refresh_names(&things);
        let mut used = WordMap::default();
        let mut visible = false;
        for info in things {
            if info.parent.is_none() {
                visible = self.runtime.painted_root(info.thing);
            }
            if !visible {
                continue;
            }
            let parent = info.parent.and_then(|p| self.names.ids.get(&p).copied());
            // Copies of one `each` share their parent and definition.
            let each = match info.parent {
                Some(p) if info.copy => {
                    let key = (p, info.def);
                    let group = match used.get(&key).or_else(|| self.groups.get(&key)) {
                        Some(&group) => group,
                        None => {
                            let group = self.next_group;
                            self.next_group = self.next_group.wrapping_add(1);
                            group
                        }
                    };
                    used.insert(key, group);
                    Some(group)
                }
                _ => None,
            };
            if self
                .runtime
                .program()
                .def(info.def)
                .is_some_and(|def| !def.leaves.of(crate::leaf!("data.pagination.source")).is_empty())
            {
                self.pagination.push(info.thing);
            }
            self.listed.push(SceneThing { id: info.mount_seq, parent, each });
        }
        self.groups = used;
        self.listing_mark = Some(self.runtime.mark());
        out.extend_from_slice(&self.listed);
    }

    fn combine_content(
        &mut self,
        a: crate::layout::Content,
        b: crate::layout::Content,
        previous: Option<&crate::layout::Content>,
    ) -> crate::layout::Content {
        a.combine(b, previous, &self.runtime.allocation_memory())
    }

    fn image_revision(&self) -> u64 {
        self.runtime.image_revision()
    }
    fn take_image_requests(&mut self) -> Vec<desen_frame::Request> {
        self.runtime.take_image_requests()
    }
    fn finish_image_paint(&mut self, painted: &[ThingId]) {
        self.runtime.finish_image_paint(painted);
    }

    fn video(&mut self, owner: ThingId) -> Option<(u64, u32, u32)> {
        self.runtime.video(self.ref_of(owner)?)
    }
    fn has_video(&self, owner: ThingId) -> bool {
        self.ref_of(owner).is_some_and(|thing| self.runtime.has_video(thing))
    }

    fn canvas_picture(
        &mut self,
        source: &Value,
        density: f64,
    ) -> Result<Option<crate::raster::Resolved>, crate::raster::DecodeError> {
        self.runtime.canvas_picture(source, density)
    }

    fn image(
        &mut self,
        owner: ThingId,
        leaf: Leaf,
        source: &Value,
        density: f64,
    ) -> Result<Option<crate::paint::images::ResolvedImage>, crate::paint::images::DecodeError> {
        self.runtime.resolve_image(owner, leaf, source, density)
    }

    fn vector_document(&mut self, source: &Value) -> EvalResult<Option<Rc<crate::paint::svg::Document>>> {
        self.runtime.vector_document(source)
    }
    fn native_values_enabled(&self, thing: ThingId) -> bool {
        self.ref_of(thing).is_some_and(|thing| self.runtime.native_values_enabled(thing))
    }
    fn navigation_snapshot_owner(&self, thing: ThingId) -> bool {
        self.ref_of(thing).is_some_and(|thing| self.runtime.navigation_snapshot_owner(thing))
    }
    fn capture_native_values(
        &mut self,
        geometry: &Geometry<'_>,
        thing: ThingId,
        bindings: &[(Leaf, Option<Value>)],
        previous: Option<&crate::runtime::native_values::NativeValues>,
        painted: crate::runtime::native_values::NativeGeometry,
    ) -> Option<Rc<crate::runtime::native_values::NativeValues>> {
        let reference = self.ref_of(thing)?;
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.capture_native_values(&mut host, reference, bindings, previous, painted)
    }

    fn leaf(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> Value {
        let Some(r) = self.ref_of(thing) else {
            let default = leaf.entry().map_or("none", |e| e.default);
            return crate::syntax::parse_expr(default).unwrap_or(Value::None);
        };
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.scene_leaf(&mut host, r, leaf)
    }

    fn selected(&mut self, geometry: &Geometry<'_>, thing: ThingId) -> bool {
        let Some(thing) = self.ref_of(thing) else { return false };
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.scene_selected(&mut host, thing)
    }

    fn text_selection_range(
        &mut self,
        geometry: &Geometry<'_>,
        thing: ThingId,
    ) -> Option<crate::text::selection::PaintRange> {
        let thing = self.ref_of(thing)?;
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.scene_text_selection_range(&mut host, thing)
    }
    fn set_text_selection_range(
        &mut self,
        geometry: &Geometry<'_>,
        thing: ThingId,
        range: Option<crate::text::selection::Range>,
    ) -> bool {
        let Some(thing) = self.ref_of(thing) else { return false };
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.set_text_selection_range(&mut host, thing, range)
    }

    fn read_leaf(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> (Value, bool) {
        let Some(r) = self.ref_of(thing) else { return (self.leaf(geometry, thing, leaf), true) };
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.scene_leaf_read(&mut host, r, leaf)
    }

    fn read_presented_leaf(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> (Value, bool) {
        let Some(r) = self.ref_of(thing) else {
            return self.read_leaf(geometry, thing, leaf);
        };
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.scene_presented_leaf_read(&mut host, r, leaf)
    }
    fn resolve_presented_reads(
        &mut self,
        thing: ThingId,
        leaves: &[Leaf],
    ) -> Option<crate::runtime::ResolvedReads> {
        let thing = self.ref_of(thing)?;
        self.runtime.resolve_presented_reads(thing, leaves)
    }
    fn retain_presented_reads(&self, thing: ThingId, leaves: &mut Vec<Leaf>) {
        if let Some(thing) = self.ref_of(thing) {
            self.runtime.retain_presented_reads(thing, leaves);
        }
    }

    fn prepare_appearances(&mut self, geometry: &Geometry<'_>, things: &[ThingId]) {
        let things: Vec<_> = things.iter().filter_map(|id| self.names.refs.get(id).copied()).collect();
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.motion_prepare_appearances(&mut host, &things);
    }
    fn appearance_painted(&mut self, thing: ThingId) {
        if let Some(thing) = self.names.refs.get(&thing).copied() {
            self.runtime.motion_appeared(thing);
        }
    }
    fn layout_settled(&mut self, geometry: &Geometry<'_>) -> bool {
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.motion_layout_settled(&mut host)
    }

    fn painted_frame(
        &mut self,
        geometry: &Geometry<'_>,
        thing: ThingId,
        frame: crate::layout::Rect,
        context: super::scene::FrameContext<'_>,
    ) -> crate::layout::Rect {
        let super::scene::FrameContext { reference, environment, time, settled } = context;
        let Some(thing) = self.ref_of(thing) else {
            return frame;
        };
        let mut host = Readouts { geometry, names: &self.names };
        let rect =
            crate::runtime::PaintedFrame { x: frame.x, y: frame.y, width: frame.width, height: frame.height };
        let environment = crate::runtime::FrameEnvironment {
            width: environment.viewport.width,
            height: environment.viewport.height,
            density: environment.density,
            rtl: environment.direction == crate::layout::Direction::Rtl,
        };
        let result = self.runtime.motion_painted_frame(
            &mut host,
            thing,
            rect,
            crate::runtime::FrameContext {
                reference: (reference.width, reference.height),
                environment,
                time,
                settled,
            },
        );
        crate::layout::Rect::new(result.x, result.y, result.width, result.height)
    }

    fn navigation_projection(
        &mut self,
        thing: ThingId,
        frame: layout::Rect,
        rtl: bool,
        now: f64,
    ) -> (layout::Rect, f64) {
        self.ref_of(thing)
            .map_or((frame, 1.0), |thing| self.runtime.navigation_projection(thing, frame, rtl, now))
    }
    fn navigation_covered(&self, thing: ThingId) -> bool {
        self.ref_of(thing).is_some_and(|thing| self.runtime.navigation_covered(thing))
    }
    fn navigation_visible(&mut self, geometry: &Geometry<'_>, thing: ThingId) -> bool {
        let Some(thing) = self.ref_of(thing) else { return false };
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.effective(&mut host, thing, crate::leaf!("existence.visible")) == Value::Boolean(true)
    }
    fn physical_in_motion(&self, thing: ThingId) -> bool {
        self.ref_of(thing).is_some_and(|thing| self.runtime.physical_in_motion(thing))
    }

    fn transform_in_motion(&self, thing: ThingId) -> bool {
        self.ref_of(thing).is_some_and(|thing| self.runtime.transform_in_motion(thing))
    }

    fn set_readout(&mut self, geometry: &Geometry<'_>, thing: ThingId, path: &str, value: Value) -> bool {
        let Some(r) = self.ref_of(thing) else { return false };
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.set_readout(&mut host, r, path, value)
    }

    fn layout_changed(&mut self, geometry: &Geometry<'_>) -> bool {
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.mark_layout_changed(&mut host) || !self.pagination.is_empty()
    }

    fn layout_updated(&mut self, thing: ThingId) -> bool {
        self.ref_of(thing).is_some_and(|thing| self.runtime.layout_updated(thing))
    }

    fn layout_update_targets(&mut self, visit: &mut dyn FnMut(ThingId)) -> bool {
        for target in self.runtime.layout_update_targets() {
            if let Some(&id) = self.names.ids.get(&target) {
                visit(id);
            }
        }
        true
    }

    fn set_on_screen(&mut self, thing: ThingId, shown: bool) -> bool {
        self.ref_of(thing).is_some_and(|r| self.runtime.set_on_screen(r, shown))
    }

    fn readout_changed(&mut self, path: &str) {
        self.runtime.mark_readout_changed(path);
    }

    fn version(&self) -> Option<u64> {
        Some(self.runtime.changes())
    }

    fn read_tracker(&self) -> Option<Rc<()>> {
        Some(self.runtime.read_tracker())
    }

    fn unchanged(&self, thing: ThingId) -> bool {
        self.ref_of(thing).is_some_and(|r| self.runtime.leaves_current(r))
    }

    fn mark(&self) -> Option<u64> {
        Some(self.runtime.mark())
    }

    fn structure_unchanged_since(&self, mark: u64) -> bool {
        self.runtime.structure_unchanged_since(mark)
    }

    fn unchanged_since(&self, thing: ThingId, mark: u64) -> bool {
        self.ref_of(thing).is_some_and(|r| self.runtime.leaves_unchanged_since(r, mark))
    }

    fn unchanged_leaves_since(&self, thing: ThingId, leaves: &[Leaf], mark: u64) -> bool {
        self.ref_of(thing).is_some_and(|r| self.runtime.read_leaves_unchanged_since(r, leaves, mark))
    }

    fn resolve_read_leaves(
        &mut self,
        thing: ThingId,
        leaves: &[Leaf],
    ) -> Option<crate::runtime::ResolvedReads> {
        let thing = self.ref_of(thing)?;
        self.runtime.resolve_read_leaves(thing, leaves)
    }

    fn take_touched(&mut self, reports: &Reports, out: &mut Vec<ThingId>) -> Option<Rc<()>> {
        out.clear();
        // A retainer's first call starts its reports: its earlier reads
        // were never reported to it, and the tracker it has not seen yet
        // tells it so.
        for owner in self.runtime.take_touched(reports) {
            if let Some(id) = self.runtime.thing_at(owner).and_then(|thing| self.names.ids.get(&thing)) {
                out.push(*id);
            }
        }
        Some(self.runtime.read_tracker())
    }

    fn resolved_reads_unchanged_since(
        &self,
        thing: ThingId,
        reads: &crate::runtime::ResolvedReads,
        mark: u64,
    ) -> bool {
        self.ref_of(thing).is_some_and(|r| self.runtime.resolved_reads_unchanged_since(reads, r, mark))
    }

    fn assigned(&self, thing: ThingId, prefix: &str) -> Option<Vec<Leaf>> {
        self.runtime.assigned(self.ref_of(thing)?, prefix)
    }

    fn retain_read_leaves(&self, thing: ThingId, leaves: &mut Vec<Leaf>) {
        if let Some(thing) = self.ref_of(thing) {
            self.runtime.retain_read_leaves(thing, leaves);
        }
    }

    fn bind_source(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> BindSource {
        let Some(r) = self.ref_of(thing) else { return BindSource::Uncontrolled };
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.bind_source(&mut host, r, leaf)
    }
}

impl Program for Running {
    fn uses_media(&self) -> bool {
        self.runtime.uses_media()
    }
    fn bind_media_frame_ids(&mut self, ids: &crate::paint::FrameIds) {
        self.runtime.bind_media_frame_ids(ids);
    }
    fn input_validation(&mut self, geometry: &Geometry<'_>, thing: ThingId) -> Option<(bool, bool)> {
        let thing = self.ref_of(thing)?;
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.input_validation(&mut host, thing)
    }

    fn semantic_journal_accountant(&self) -> Option<Rc<dyn Fn(usize, usize)>> {
        let owner = std::cell::RefCell::new(self.runtime.allocation_memory().own(0));
        Some(Rc::new(move |least, most| {
            let header = 2 * std::mem::size_of::<usize>() + std::mem::size_of_val(&owner);
            owner.borrow_mut().resize_bounds(least + header, most + header);
        }))
    }

    fn account_semantics(&mut self, least: usize, most: usize) {
        if let Some(allocation) = &mut self.semantics_allocation {
            allocation.resize_bounds(least, most);
        } else {
            self.semantics_allocation = Some(self.runtime.allocation_memory().own_bounds(least, most));
        }
    }

    fn uses_announcements(&self) -> bool {
        self.runtime.program().defs.iter().any(|def| {
            def.leaves.slot(crate::leaf!("accessibility.role")).is_some()
                || def.leaves.slot(crate::leaf!("accessibility.live-region.politeness")).is_some()
        })
    }
    fn set_announcement_sink(&mut self, sink: Rc<dyn Fn(Vec<desen_frame::Announcement>)>) {
        self.announcement_sink = Some(sink);
    }

    fn semantics_set(&self, thing: ThingId) -> Option<(usize, usize)> {
        self.ref_of(thing).and_then(|r| self.runtime.semantics_set(r))
    }

    fn begin_motion_frame(&mut self) {
        self.runtime.motion_begin_frame();
    }
    fn motion_frame(&mut self, geometry: &Geometry<'_>, time: f64) -> bool {
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.motion_frame(&mut host, time)
    }
    fn motion_schedule(&self) -> (bool, Option<f64>) {
        self.runtime.motion_schedule()
    }

    fn take_closed_focus_scopes(&mut self) -> Vec<crate::interaction::focus::ClosedScope<ThingId>> {
        std::mem::take(&mut self.closed_focus_scopes)
    }

    fn source_system(&mut self, allow: bool) {
        self.runtime.configure_source_system(allow);
    }
    fn forward_source_request(
        &mut self,
        owner: runtime::library_live::SourceOwner,
        request: desen_frame::Request,
    ) -> Result<Option<desen_frame::Request>, desen_frame::DataPart> {
        self.runtime.forward_source_request(owner, request)
    }
    fn source_reply_route(
        &mut self,
        parent: u64,
        terminal: bool,
    ) -> Option<runtime::forwarded_system::ForwardRoute> {
        self.runtime.source_reply_route(parent, terminal)
    }
    fn cancel_source_request(
        &mut self,
        owner: runtime::library_live::SourceOwner,
        child: u64,
    ) -> Option<desen_frame::Request> {
        self.runtime.cancel_source_request(owner, child)
    }
    fn retire_source_requests(&mut self, owner: runtime::library_live::SourceOwner) -> Vec<(u64, u64)> {
        self.runtime.retire_source_requests(owner)
    }

    fn reload_state(&self) -> Result<runtime::ReloadState, Vec<Diagnostic>> {
        self.runtime.reload_state()
    }
    fn retire_source_media(
        &mut self,
        owner: runtime::library_live::SourceOwner,
    ) -> Vec<desen_frame::Request> {
        self.runtime.retire_source_media(owner)
    }
    fn source_modes(&mut self, modes: crate::value::Record) {
        self.runtime.set_root_modes(modes);
    }
    fn source_samples(&mut self, options: runtime::SampleOptions) {
        self.runtime.configure_source_samples(options);
    }
    fn sample_configuration_pending(&self) -> bool {
        self.runtime.sample_configuration_pending()
    }
    fn sample_configuration(&mut self, geometry: &Geometry<'_>, time: f64) -> Effects {
        let previous = self.runtime.root();
        let mut host = Readouts { geometry, names: &self.names };
        let result = self.runtime.sample_configuration(&mut host, time);
        self.complete(geometry, previous, result)
    }
    fn take_source_notifications(&mut self) -> Vec<runtime::SourceNotification> {
        self.runtime.take_source_notifications()
    }
    fn source_options(
        &mut self,
        geometry: &Geometry<'_>,
        parameters: crate::value::Record,
        modes: crate::value::Record,
        time: f64,
    ) -> Effects {
        let previous = self.runtime.root();
        let mut host = Readouts { geometry, names: &self.names };
        let result = self.runtime.source_options(&mut host, parameters, modes, time);
        self.complete(geometry, previous, result)
    }
    fn child_seed(&mut self) -> Option<u64> {
        Some(self.runtime.child_seed())
    }
    fn source_sites(&mut self, geometry: &Geometry<'_>) -> Vec<crate::runtime::library_live::SourceSite> {
        let mut host = Readouts { geometry, names: &self.names };
        let mut sites = self.runtime.package_sites(&mut host);
        for site in &mut sites {
            let local = host.geometry(Some(site.thing));
            if local.laid_out(site.thing) {
                site.viewport =
                    local.content(site.thing, Space::Local).ok().map(|rect| (rect.width, rect.height));
            }
        }
        sites
    }

    fn data_pending(&self) -> bool {
        self.runtime.data_pending()
    }
    fn begin_data_frame(&mut self) {
        self.runtime.begin_sample_frame();
    }
    fn end_data_frame(&mut self) {
        self.runtime.end_sample_frame();
    }
    fn data_frame_due(&self) -> Option<f64> {
        self.runtime.sample_frame_due()
    }
    fn data_due(&self) -> Option<f64> {
        self.runtime.sample_due()
    }
    fn data_animating(&self) -> bool {
        self.runtime.sample_progressing()
    }
    fn data_tasks(&mut self, geometry: &Geometry<'_>, time: f64) -> Effects {
        let previous = self.runtime.root();
        let mut host = Readouts { geometry, names: &self.names };
        let result = self.runtime.sample_tasks(&mut host, time);
        self.complete(geometry, previous, result)
    }
    fn data_frame(&mut self, geometry: &Geometry<'_>, time: f64) -> Effects {
        let previous = self.runtime.root();
        let mut host = Readouts { geometry, names: &self.names };
        let result = self.runtime.sample_progress(&mut host, time);
        self.complete(geometry, previous, result)
    }

    fn clock_timers(&mut self) -> Vec<runtime::ClockTimer> {
        self.runtime.clock_timers()
    }

    fn clock_task(&mut self, geometry: &Geometry<'_>, timers: &[runtime::ClockTimer], time: f64) -> Effects {
        let previous = self.runtime.root();
        let mut host = Readouts { geometry, names: &self.names };
        let result = self.runtime.clock_task(&mut host, timers, time);
        self.complete(geometry, previous, result)
    }

    fn action_timers(&mut self, time: f64) -> Vec<runtime::ActionTimer> {
        self.runtime.action_timers(time)
    }

    fn action_timer_task(&mut self, geometry: &Geometry<'_>, timer: runtime::ActionTimer) -> Effects {
        let previous = self.runtime.root();
        let mut host = Readouts { geometry, names: &self.names };
        let result = self.runtime.action_timer_task(&mut host, timer);
        self.complete(geometry, previous, result)
    }

    fn clock_due(&mut self) -> Option<f64> {
        self.runtime.clock_due()
    }

    fn input_files(&mut self, files: &[desen_frame::File]) -> EvalResult<Value> {
        self.runtime.input_files(files)
    }

    fn clipboard_payload(&self, pasted: Option<&str>) -> Value {
        self.runtime.clipboard_payload(pasted)
    }

    fn focus_failed(&mut self, request: &runtime::FocusRequest) {
        self.runtime.focus_failed(request);
    }

    fn resolve_focus(&mut self, geometry: &Geometry<'_>, request: &runtime::FocusRequest) -> Option<ThingId> {
        let mut host = Readouts { geometry, names: &self.names };
        let target = self.runtime.resolve_focus(&mut host, request)?;
        self.id_of(target)
    }
    fn launch(&mut self, geometry: &Geometry<'_>, launch: &Launch, t: f64) -> Effects {
        let previous = self.runtime.root();
        self.modality = Some(launch.environment.modality);
        let options = LaunchOptions {
            seed: launch.seed,
            time: t,
            environment: launch.environment.clone(),
            storage: launch.storage.clone(),
            deep_link: launch.deep_link.clone(),
        };
        let mut host = Readouts { geometry, names: &self.names };
        let result = self.runtime.launch(&mut host, options);
        self.complete(geometry, previous, result)
    }

    fn environment(&mut self, geometry: &Geometry<'_>, update: &EnvironmentUpdate) {
        if let Some(modality) = update.modality {
            self.modality = Some(modality);
        }
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.environment_writes(&mut host, update);
    }

    fn begin_task(&mut self, geometry: &Geometry<'_>, kind: TaskKind, t: f64) {
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.begin_task(&mut host, task_kind(kind), t);
    }

    fn dispatch(
        &mut self,
        geometry: &Geometry<'_>,
        target: ThingId,
        event: &Event,
        payload: &Payload,
    ) -> Outcome {
        let Some(r) = self.ref_of(target) else { return Outcome::default() };
        let payload = self.payload(payload);
        let mut host = Readouts { geometry, names: &self.names };
        outcome(self.runtime.dispatch(&mut host, r, &Running::event(event), &payload))
    }

    fn dispatch_phase(
        &mut self,
        geometry: &Geometry<'_>,
        target: ThingId,
        event: &Event,
        payload: &Payload,
        phase: runtime::DispatchPhase,
        typing: Option<bool>,
    ) -> Outcome {
        let Some(r) = self.ref_of(target) else { return Outcome::default() };
        let payload = self.payload(payload);
        let mut host = Readouts { geometry, names: &self.names };
        outcome(self.runtime.dispatch_phase(&mut host, r, &Running::event(event), &payload, phase, typing))
    }

    fn dispatch_keyboard(
        &mut self,
        geometry: &Geometry<'_>,
        target: ThingId,
        event: &Event,
        payload: &Payload,
        typing: bool,
    ) -> Outcome {
        let Some(r) = self.ref_of(target) else { return Outcome::default() };
        let payload = self.payload(payload);
        let mut host = Readouts { geometry, names: &self.names };
        outcome(self.runtime.dispatch_keyboard(&mut host, r, &Running::event(event), &payload, typing))
    }

    fn history_input(&mut self, input: HistoryInput<ThingId>) {
        let input = match input {
            HistoryInput::PointerPress(pointer) => HistoryInput::PointerPress(pointer),
            HistoryInput::PointerEnd(pointer) => HistoryInput::PointerEnd(pointer),
            HistoryInput::PointerCancelAll => HistoryInput::PointerCancelAll,
            HistoryInput::Gesture { kind, phase } => HistoryInput::Gesture { kind, phase },
            HistoryInput::Keyboard => HistoryInput::Keyboard,
            HistoryInput::MoveKey { thing, key, repeat, release } => {
                let Some(thing) = self.ref_of(thing) else { return };
                HistoryInput::MoveKey { thing, key, repeat, release }
            }
            HistoryInput::Typing { thing } => {
                let Some(thing) = self.ref_of(thing) else { return };
                HistoryInput::Typing { thing }
            }
            HistoryInput::Boundary => HistoryInput::Boundary,
        };
        self.runtime.history_input(input);
    }

    fn history_sync(&mut self, active: bool) {
        self.runtime.history_sync(active);
    }

    fn reload_layout_complete(&mut self) {
        self.runtime.reload_layout_complete();
    }

    fn history_layout_complete(&mut self) {
        self.runtime.history_layout_complete();
    }

    fn layout_completed(&mut self, geometry: &Geometry<'_>) {
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.layout_completed(&mut host);
    }

    fn layout_visibility(&mut self, geometry: &Geometry<'_>) {
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.layout_visibility(&mut host);
        for &thing in &self.pagination {
            let Some(id) = self.names.ids.get(&thing).copied() else { continue };
            let Some(measured) = geometry.pagination(id) else { continue };
            let start = self
                .runtime
                .leaf_symbol(&mut host, thing, crate::leaf!("data.pagination.edge"))
                .is_some_and(|edge| &*edge == "start");
            let size = if measured.horizontal { measured.visible.width } else { measured.visible.height };
            let threshold =
                match self.runtime.leaf(&mut host, thing, crate::leaf!("data.pagination.threshold")) {
                    Value::Number(value) => value,
                    Value::Length { px, pct } => px + pct * size / 100.0,
                    _ => continue,
                };
            let (before, after, visible_before, visible_after) = if measured.horizontal {
                (measured.bounds.x, measured.bounds.right(), measured.visible.x, measured.visible.right())
            } else {
                (measured.bounds.y, measured.bounds.bottom(), measured.visible.y, measured.visible.bottom())
            };
            let distance = if start { visible_before - before } else { after - visible_after };
            if !threshold.is_finite() || distance.max(0.0) > threshold.max(0.0) {
                continue;
            }
            let scroller = match measured.scroller {
                Some(id) => {
                    let Some(reference) = self.names.refs.get(&id).copied() else { continue };
                    Some(reference)
                }
                None => None,
            };
            self.runtime.paginate(
                &mut host,
                thing,
                start,
                runtime::PaginationMeasurement { scroller, offset: measured.offset, size: measured.size },
            );
        }
    }

    fn layout_completion_pending(&self) -> bool {
        self.runtime.layout_completion_pending()
    }

    fn history_key(&mut self, geometry: &Geometry<'_>, target: ThingId, command: HistoryCommand) -> bool {
        let Some(target) = self.ref_of(target) else { return false };
        let redo = command == HistoryCommand::Redo;
        let Some(owner) = self.runtime.history_nearest(target, redo) else { return false };
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.history_undo(&mut host, owner, redo)
    }

    fn history_bound(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> bool {
        let Some(thing) = self.ref_of(thing) else { return false };
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.history_bound(&mut host, thing, leaf)
    }

    fn enqueue(
        &mut self,
        _geometry: &Geometry<'_>,
        target: ThingId,
        event: &Event,
        payload: &Payload,
        ended: bool,
    ) {
        let Some(r) = self.ref_of(target) else { return };
        let (event, payload) = (Running::event(event), self.payload(payload));
        if ended {
            self.runtime.enqueue_to_disabled(r, &event, &payload);
        } else {
            self.runtime.enqueue(r, &event, &payload);
        }
    }

    /// The runtime hands back only the ontology events built-ins queued, at
    /// things the engine named when it queued them; one it can no longer
    /// name has no built-ins to run here.
    fn drain_emits(&mut self, geometry: &Geometry<'_>) -> Option<QueuedEvent> {
        loop {
            let queued = {
                let mut host = Readouts { geometry, names: &self.names };
                self.runtime.drain_emits(&mut host)?
            };
            let runtime::Event::Ontology { path, filters } = queued.event else { continue };
            let Some(target) = self.id_of(queued.target) else { continue };
            return Some(QueuedEvent {
                target,
                event: Event { path, filters },
                payload: self.engine_payload(&queued.payload),
                outcome: outcome(queued.outcome),
            });
        }
    }

    fn drag_offer(
        &mut self,
        payload: &Value,
        input: u64,
        pointer: u64,
        effect: desen_frame::DragEffect,
    ) -> crate::eval::EvalResult<Option<desen_frame::DragOffer>> {
        self.runtime.drag_offer(payload, input, pointer, effect)
    }
    fn refresh_drag_offer(
        &mut self,
        id: u64,
        payload: &Value,
        input: u64,
        pointer: u64,
        effect: desen_frame::DragEffect,
    ) -> crate::eval::EvalResult<Option<desen_frame::DragOffer>> {
        self.runtime.refresh_drag_offer(id, payload, input, pointer, effect)
    }
    fn close_drag_offer(&mut self, id: u64) {
        self.runtime.close_drag_offer(id);
    }

    fn data(&mut self, geometry: &Geometry<'_>, reply: &desen_frame::message::DataReply, t: f64) -> Effects {
        let previous = self.runtime.root();
        let mut host = Readouts { geometry, names: &self.names };
        let result = self.runtime.data_task(&mut host, t, reply);
        self.complete(geometry, previous, result)
    }

    fn response(&mut self, geometry: &Geometry<'_>, reply: &desen_frame::Response, t: f64) -> Effects {
        let previous = self.runtime.root();
        let mut host = Readouts { geometry, names: &self.names };
        let result = self.runtime.response_task(&mut host, t, reply);
        self.complete(geometry, previous, result)
    }

    fn mounted(&self, thing: ThingId) -> Option<bool> {
        Some(self.ref_of(thing).is_some_and(|r| self.runtime.is_mounted(r)))
    }

    fn deep_link(&mut self, geometry: &Geometry<'_>, url: &str) -> bool {
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.deep_link(&mut host, url)
    }

    fn history_back(&mut self, geometry: &Geometry<'_>, url: &str) -> bool {
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.history_back(&mut host, url)
    }

    fn navigate_back(&mut self, geometry: &Geometry<'_>) -> bool {
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.navigate_back(&mut host)
    }

    fn navigation_target(&self, focused: Option<ThingId>) -> Option<ThingId> {
        let root = self.runtime.root()?;
        if let Some(id) = focused
            && let Some(mut thing) = self.ref_of(id)
        {
            while let Some(parent) = self.runtime.parent(thing) {
                thing = parent;
            }
            if thing == root {
                return Some(id);
            }
        }
        self.id_of(root)
    }

    fn end_task(&mut self, geometry: &Geometry<'_>) -> Effects {
        let previous = self.runtime.root();
        let mut host = Readouts { geometry, names: &self.names };
        let result = self.runtime.end_task(&mut host);
        self.complete(geometry, previous, result)
    }

    /// The runtime writes environment readouts only in environment tasks,
    /// so a modality change runs one right before the input's task.
    fn set_modality(&mut self, geometry: &Geometry<'_>, modality: Modality, t: f64) -> Effects {
        if self.modality == Some(modality) {
            return Effects::default();
        }
        self.modality = Some(modality);
        let update = EnvironmentUpdate { modality: Some(modality), ..EnvironmentUpdate::default() };
        let previous = self.runtime.root();
        let mut host = Readouts { geometry, names: &self.names };
        let result = self.runtime.environment_task(&mut host, t, &update);
        self.complete(geometry, previous, result)
    }

    fn selection_anchor(&self, scope: ThingId) -> Option<ThingId> {
        let scope = self.ref_of(scope)?;
        let anchor = self.runtime.selection_anchor(scope)?;
        self.names.ids.get(&anchor).copied()
    }

    fn set_selection_anchor(&mut self, scope: ThingId, anchor: Option<ThingId>) {
        if let Some(scope) = self.ref_of(scope) {
            let anchor = anchor.and_then(|anchor| self.ref_of(anchor));
            self.runtime.set_selection_anchor(scope, anchor);
        }
    }

    fn write_bind(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf, value: Value) -> bool {
        let Some(r) = self.ref_of(thing) else { return false };
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.builtin_write(&mut host, r, leaf, value).unwrap_or(false)
    }

    fn take_diagnostics(&mut self) -> Vec<Diagnostic> {
        self.runtime.take_diagnostics()
    }

    #[cfg(test)]
    fn oracle_materialize_declarations(&mut self) {
        self.runtime.oracle_materialize_caches();
    }

    #[cfg(test)]
    fn oracle_evict_caches(&mut self) {
        self.runtime.oracle_evict_all_caches();
        self.listing_mark = None;
        self.names.last_ref.set(None);
    }

    #[cfg(test)]
    fn oracle_observation_with_aliases<'a>(
        &'a self,
        aliases: &crate::runtime::oracle::OracleAliases<'a>,
    ) -> Option<crate::runtime::OracleObservation> {
        Some(self.runtime.oracle_observation_with_aliases(aliases))
    }

    #[cfg(test)]
    fn oracle_observation_with_input<'a>(
        &'a self,
        aliases: &crate::runtime::oracle::OracleAliases<'a>,
        values: &[&'a Value],
        focus: &[&'a crate::runtime::FocusRequest],
    ) -> (
        Option<crate::runtime::OracleObservation>,
        Vec<crate::runtime::OracleValue>,
        Vec<crate::runtime::OracleValue>,
    ) {
        let (runtime, values, focus) = self.runtime.oracle_observation_with_input(aliases, values, focus);
        (Some(runtime), values, focus)
    }
    #[cfg(test)]
    fn oracle_identity(&self, thing: ThingId) -> Option<String> {
        // Directly borrow the actual listing map: ref_of updates a lookup
        // memo/counter and is intentionally not used by this observer.
        self.runtime.identity(*self.names.refs.get(&thing)?).map(|s| s.to_string())
    }

    #[cfg(test)]
    fn oracle_observation(&self) -> Option<crate::runtime::OracleObservation> {
        Some(self.runtime.oracle_observation())
    }

    fn identity(&self, thing: ThingId) -> Option<Rc<str>> {
        self.runtime.identity(self.ref_of(thing)?)
    }

    fn handles(&self, thing: ThingId, path: &str) -> bool {
        self.ref_of(thing).is_some_and(|r| self.runtime.handles(r, path))
    }

    fn state(&mut self, geometry: &Geometry<'_>, thing: ThingId, name: &str) -> Option<Value> {
        let r = self.ref_of(thing)?;
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.state(&mut host, r, name)
    }

    fn source_fields(
        &mut self,
        geometry: &Geometry<'_>,
        source: &crate::value::SourceRef,
    ) -> crate::eval::env::EvalResult<Value> {
        let mut host = Readouts { geometry, names: &self.names };
        self.runtime.source_fields(&mut host, source)
    }
}
